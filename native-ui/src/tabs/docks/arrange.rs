//! Arrange views for the command line. It names each view, checks what the
//! mouse cannot do and then uses the same moves as a drag.
use super::{Axis, Context, Dock, Item, Kind, Rect, Side, Tabs, Tile, Window};
use crate::tabs::{pane_drag::Source, surface::Drag};
use anyhow::{Result, bail, ensure};
use gladterm_control::commands::{
    Code, Failure,
    dock::{DockInfo, ViewInfo},
};
use gpui::App;
use std::collections::HashSet;

/// A place for a view. The split says on which side of the target.
pub(in crate::tabs) enum Spot {
    Dock(Side, Option<Item>, Option<(Axis, bool)>),
    Tab(Option<u64>, Option<(Axis, bool)>),
}

impl Item {
    pub(in crate::tabs) fn number(&self) -> Option<u64> {
        (!matches!(self, Self::Plugin(_))).then(|| self.id())
    }

    /// The first part of a name, which is enough if a window has only one.
    pub(in crate::tabs) fn kind(&self) -> &'static str {
        match self {
            Self::Sessions(_) => "sessions",
            Self::Builtin(Kind::Files, _) => "files",
            Self::Builtin(Kind::Editor, _) => "editor",
            Self::Builtin(Kind::Git, _) => "git",
            Self::Plugin(_) => "plugin",
            Self::Agent(..) => "agent",
            Self::Host(..) => "host",
        }
    }

    /// The name on the command line. The number never moves to another view.
    pub(in crate::tabs) fn name(&self) -> String {
        match self {
            Self::Plugin(name) => format!("plugin:{name}"),
            _ => format!("{}:{}", self.kind(), self.id()),
        }
    }
}

impl Side {
    pub(in crate::tabs) fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }
}

impl Dock {
    pub(super) fn stacks(&self) -> Vec<Vec<String>> {
        let Some(group) = &self.group else {
            return vec![];
        };
        let mut stacks: Vec<Vec<u64>> = vec![];
        group.tree.for_each_pane(&mut |key| {
            if !stacks.iter().any(|stack| stack.contains(&key)) {
                stacks.push(group.tree.members(key).to_vec());
            }
        });
        let name = |key: u64| self.items[key as usize].name();
        stacks
            .into_iter()
            .map(|stack| stack.into_iter().map(name).collect())
            .collect()
    }
}

impl Tabs {
    /// Say that the contents or the size of a dock changed.
    pub(in crate::tabs) fn dock_changed(&self, side: Side) {
        self.changed("dock.changed", || {
            let dock = &self.docks.slots[side as usize];
            serde_json::json!({
                "side": side.name(), "size": dock.size, "stacks": dock.stacks(),
                "active": dock.active().map(Item::name),
            })
        });
    }

    /// The dock next to which a view in a tab already is.
    pub(super) fn pin_side(&self, key: u64, item: &Item) -> Side {
        let group = self.groups.iter().find(|group| group.tree.contains(key));
        match group.map(|group| &group.tree) {
            Some(Tile::Split {
                axis: Axis::Across,
                panes,
                ..
            }) => {
                if panes[0].contains(key) {
                    Side::Left
                } else {
                    Side::Right
                }
            }
            Some(Tile::Split {
                axis: Axis::Down,
                panes,
                ..
            }) if panes[1].contains(key) => Side::Bottom,
            _ => item.edge(),
        }
    }

    pub(in crate::tabs) fn set_dock_size(&mut self, side: Side, size: f32, w: &Window) {
        let window = Rect::from_window(w.viewport_size()).length(side.axis());
        self.docks.slots[side as usize].size = size.clamp(
            if side == Side::Bottom { 112. } else { 170. },
            (window - 100.).max(170.),
        );
    }

    /// Refuse while the user is in the middle of something in this window.
    pub(in crate::tabs) fn arrangeable(&self, cx: &App) -> Result<()> {
        ensure!(
            self.can_move_view(cx)
                && self.dialog.is_none()
                && self.view_menu.is_none()
                && self.drag.is_none()
                && !cx.has_active_drag(),
            "Finish the open dialog, menu, drag or message in this window first."
        );
        Ok(())
    }

    /// The tool that has the keyboard, in any of its fields. `render_tool` names
    /// each tool in the tree that GPUI searches for the focus.
    pub(in crate::tabs) fn focused_tool(&self, w: &Window, cx: &App) -> Option<Item> {
        // GPUI panics if it searches a window before the first frame.
        let drawn = w.focused(cx).is_some_and(|focus| focus.is_rendered(w));
        let path = if drawn { w.context_stack() } else { Vec::new() };
        self.items()
            .find(|item| {
                let name = item.name();
                path.iter().any(|context| context.contains(&name))
            })
            // A window that is not drawn has an old tree.
            .or_else(|| self.items().find(|item| self.holds_focus(item, w, cx)))
            .cloned()
    }

    fn holds_focus(&self, item: &Item, w: &Window, cx: &App) -> bool {
        match item {
            Item::Sessions(_) => *item == self.session_item() && self.sessions.focus.is_focused(w),
            Item::Host(id, _) => {
                let view = self.docks.hosts.get(id);
                view.is_some_and(|view| view.read(cx).focus.is_focused(w))
            }
            _ => self.docks.panes.get(item).is_some_and(|pane| {
                let editor = pane.view.read(cx).editor_focus();
                pane.focus.is_focused(w) || editor.is_some_and(|focus| focus.is_focused(w))
            }),
        }
    }

    /// Arrange something. Without `focus` the keyboard, the selected pane and
    /// the views that shortcuts use stay the same.
    pub(in crate::tabs) fn quietly<T>(
        &mut self,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) -> Result<T>,
    ) -> Result<T> {
        self.arrangeable(cx)?;
        if focus {
            return work(self, w, cx);
        }
        let keyboard = w.focused(cx);
        let owner = self.focused_tool(w, cx);
        let before = self.groups.get(self.group).map(|group| group.selected);
        let (zoomed, last_tab, last_terminal) = (self.zoomed, self.last_tab, self.last_terminal);
        let recent = self.docks.recent.clone();
        let picker = self.session_pane();
        let result = work(self, w, cx);
        if self.panel.is_some() {
            return result;
        }
        let exists = |key: &u64| self.groups.iter().any(|g| g.tree.contains(*key));
        let selected = before.filter(exists);
        let last_tab = last_tab.filter(exists);
        let last_terminal = last_terminal.filter(exists).or(self.last_terminal);
        let zoomed = zoomed.filter(|key| Some(*key) == selected);
        if let Some(key) = selected
            && (self.groups[self.group].selected != key || zoomed != self.zoomed)
        {
            self.zoomed = zoomed;
            self.select_view(key, w, cx);
        }
        self.last_tab = last_tab;
        self.last_terminal = last_terminal;
        self.docks.recent = recent;
        self.sync_folder_sources(cx);
        if let Some(id) = picker.filter(|id| self.session_ids().any(|other| other == *id)) {
            self.sessions.activate(id, cx);
        }
        // What was closed cannot take the keyboard back. The start page has no
        // use for it once a tab is there.
        let open = match owner {
            Some(item) => self.items().any(|other| *other == item),
            None => selected.is_some() || before.is_none() && self.groups.is_empty(),
        };
        if let Some(focus) = keyboard.filter(|_| open) {
            w.focus(&focus, cx);
        }
        if self.sessions_visible() && self.sessions.focus.contains_focused(w, cx) {
            self.focus_sessions(w, cx);
        } else {
            self.title(w, cx);
        }
        result
    }

    /// Find an open view by its name.
    pub(in crate::tabs) fn view_named(&self, name: &str) -> Result<Item> {
        let number: Option<u64> = name.parse().ok();
        let mut found: Vec<_> = self
            .items()
            .filter(|item| !matches!(item, Item::Agent(..)))
            .filter(|item| {
                item.name() == name
                    || item.kind() == name
                    || number.is_some() && item.number() == number
            })
            .collect();
        if found.len() > 1 {
            let mut names: Vec<_> = found.iter().map(|item| item.name()).collect();
            names.sort();
            return Err(Failure::usage(format!(
                "This window has several. Choose one of {}.",
                names.join(", ")
            ))
            .into());
        }
        found.pop().cloned().ok_or_else(|| {
            if name == "notifications" {
                return Failure::usage(
                    "Notifications are no view. Open their list with gladterm notification open.",
                )
                .into();
            }
            Failure::missing(format!(
                "No open view {name:?} in this window. See dock list."
            ))
            .into()
        })
    }

    pub(in crate::tabs) fn dock_info(&self, window: u64, side: Side) -> DockInfo {
        let dock = &self.docks.slots[side as usize];
        let ends = |rect: Rect| match side.axis() {
            Axis::Across => (rect.x, rect.x + rect.w),
            Axis::Down => (rect.y, rect.y + rect.h),
        };
        let shown = self
            .geometry
            .docks
            .iter()
            .filter(|(other, ..)| *other == side)
            .map(|(.., rect)| ends(*rect))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .map_or(0., |(start, end)| end - start);
        DockInfo {
            window,
            side: side.name().into(),
            size: dock.size,
            shown,
            stacks: dock.stacks(),
            active: dock.active().map(Item::name),
        }
    }

    pub(in crate::tabs) fn view_info(&self, window: u64, item: &Item, cx: &App) -> ViewInfo {
        let side = self.docks.edge(item);
        let pane = self.tool_id(item);
        let group = pane.and_then(|key| self.groups.iter().position(|g| g.tree.contains(key)));
        let stack = if let Some(side) = side {
            let dock = &self.docks.slots[side as usize];
            let members = dock.members(dock.index(item));
            members.into_iter().map(Item::name).collect()
        } else if let (Some(group), Some(key)) = (group, pane) {
            let name = |key: &u64| {
                self.tools
                    .get(key)
                    .map_or_else(|| key.to_string(), Item::name)
            };
            self.groups[group]
                .tree
                .members(key)
                .iter()
                .map(name)
                .collect()
        } else {
            vec![]
        };
        let path = self.docks.panes.get(item).and_then(|pane| {
            let view = pane.view.read(cx);
            match item {
                Item::Builtin(Kind::Editor, _) => view.file().map(|p| p.to_owned()),
                _ => Some(view.root().to_owned()),
            }
        });
        ViewInfo {
            window,
            name: item.name(),
            view: item.number(),
            title: item.caption(cx),
            place: match (side, pane) {
                (Some(side), _) => side.name(),
                (None, Some(_)) => "tab",
                (None, None) => "closed",
            }
            .into(),
            tab: group.map(|group| group + 1),
            pane,
            stack,
            visible: self.tool_visible(item),
            path: path.map(|path| path.to_string_lossy().into_owned()),
        }
    }

    pub(in crate::tabs) fn view_infos(&self, window: u64, cx: &App) -> Vec<ViewInfo> {
        let mut views: Vec<_> = self
            .items()
            .filter(|item| !matches!(item, Item::Agent(..)))
            .map(|item| self.view_info(window, item, cx))
            .collect();
        views.sort_by_key(|view| (view.tab, view.pane));
        views
    }

    /// Put an open or a new view somewhere in this window.
    pub(in crate::tabs) fn put_view(
        &mut self,
        item: &Item,
        spot: Spot,
        position: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if let Item::Builtin(Kind::Files, _) = item
            && !self.items().any(|other| other == item)
        {
            self.docks.initial_folder = self.files_folder(cx);
        }
        let result = self.put(item, spot, w, cx);
        self.docks.initial_folder = None;
        result?;
        if let Some(position) = position {
            let position = position.saturating_sub(1);
            if let Some(side) = self.docks.edge(item) {
                let dock = &mut self.docks.slots[side as usize];
                let key = dock.index(item);
                dock.group.as_mut().unwrap().tree.reorder(key, position);
                self.dock_changed(side);
            } else if let Some(key) = self.tool_id(item)
                && let Some(group) = self.groups.iter_mut().find(|g| g.tree.contains(key))
            {
                group.tree.reorder(key, position);
            }
            self.reflow(w, cx);
        }
        Ok(())
    }

    fn put(
        &mut self,
        item: &Item,
        spot: Spot,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        match spot {
            Spot::Dock(side, target, split) => {
                let dock = &self.docks.slots[side as usize];
                if let Some(target) = &target {
                    ensure!(
                        dock.items.contains(target),
                        Failure::usage(format!(
                            "{} is not in the {} dock.",
                            target.name(),
                            side.name()
                        ))
                    );
                    ensure!(
                        target != item,
                        Failure::usage("Choose another view with --beside.")
                    );
                }
                let target = match target {
                    None if split.is_some() => {
                        let active = dock.active().filter(|active| *active != item);
                        let other = active.or_else(|| dock.items.iter().find(|v| *v != item));
                        Some(other.cloned().ok_or_else(|| {
                            Failure::usage(format!(
                                "The {} dock has nothing else to split.",
                                side.name()
                            ))
                        })?)
                    }
                    target => target,
                };
                let together = target.as_ref().is_some_and(|target| {
                    dock.items.contains(item)
                        && dock.members(dock.index(target)).contains(&item)
                        && split.is_none()
                });
                match target.filter(|_| !together) {
                    Some(target) => self.drop_tool(side, item.clone(), target, split, w, cx),
                    None => self.place_fixed(item.clone(), side, w, cx),
                }
            }
            Spot::Tab(target, split) => {
                let own = self.tool_id(item);
                if let Some(target) = target {
                    // It can close while the user reads a question.
                    ensure!(
                        self.tab_with(target).is_some(),
                        Failure::missing("The pane was closed.")
                    );
                    ensure!(
                        own != Some(target),
                        Failure::usage("Choose another pane with --beside.")
                    );
                    if !self.groups[self.group].tree.contains(target) {
                        // The room for a split depends on the visible tab.
                        self.select_view(target, w, cx);
                    }
                    if let Some((axis, _)) = split {
                        ensure!(
                            own.map_or_else(
                                || self.room_for_split(target, axis, w),
                                |own| self.room_after_move(own, target, axis),
                            ),
                            "Enlarge this pane or close another view before splitting it again."
                        );
                    }
                }
                let source = own.map_or_else(|| Source::Pinned(item.clone()), Source::View);
                self.place_view(source, target, split, w, cx);
            }
        }
        ensure!(
            self.panel.is_none() && self.items().any(|other| other == item),
            "The window refused this. Finish what is open in it and try again."
        );
        Ok(())
    }

    /// Close views, but never one with unsaved changes or a commit message.
    pub(in crate::tabs) fn close_views(
        &mut self,
        items: &[Item],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let editors: Vec<_> = items.iter().filter_map(|item| self.editor(item)).collect();
        ensure!(
            !self.needs_save(&editors, cx),
            "Save or discard the unsaved changes in the Editor first."
        );
        ensure!(
            self.unsaved_hosts(items, cx).is_empty(),
            "Save or discard the unsaved changes in Files on the host first."
        );
        ensure!(
            self.commit_messages(items, cx).is_none(),
            "Commit or clear the message in Git first."
        );
        // Hiding leaves the list of what was closed last alone.
        for item in items {
            if let Some(side) = self.docks.edge(item) {
                self.remove_docked(side, item, w, cx);
            } else if let Some(key) = self.tool_id(item) {
                self.remove_pages(&HashSet::from([key]), w, cx);
                self.finish_pending(None, w, cx);
            }
        }
        ensure!(
            self.panel.is_none(),
            "The window asks something. Answer there first."
        );
        Ok(())
    }

    /// Wait for a copy or a save before a view changes its window.
    pub(in crate::tabs) fn check_idle_view(&self, item: &Item, cx: &App) -> Result<()> {
        ensure!(
            self.docks.panes.get(item).is_none_or(|pane| {
                let view = pane.view.read(cx);
                !view.busy() && !view.editor_saving()
            }),
            "Wait until the current operation of this view is finished."
        );
        Ok(())
    }

    pub(in crate::tabs) fn resize_dock(
        &mut self,
        side: Side,
        size: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.check_dock(side)?;
        self.set_dock_size(side, size, w);
        self.after_resize(side, w, cx);
        Ok(())
    }

    /// The size with which a dock opens.
    pub(in crate::tabs) fn usual_dock_size(&self, side: Side) -> f32 {
        self.docks.slots[side as usize].usual_size()
    }

    pub(in crate::tabs) fn resize_stack(
        &mut self,
        item: &Item,
        share: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Side> {
        let Some(side) = self.docks.edge(item) else {
            bail!(Failure::usage(format!(
                "{} is in a tab. Resize its pane with pane resize.",
                item.name()
            )));
        };
        self.check_dock(side)?;
        let dock = &mut self.docks.slots[side as usize];
        let key = dock.index(item);
        ensure!(
            dock.group.as_mut().unwrap().tree.share(key, share),
            Failure::usage(format!("The {} dock is not split.", side.name()))
        );
        self.after_resize(side, w, cx);
        Ok(side)
    }

    pub(in crate::tabs) fn balance_dock(
        &mut self,
        side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.check_dock(side)?;
        let group = self.docks.slots[side as usize].group.as_mut();
        group.unwrap().tree.balance();
        self.after_resize(side, w, cx);
        Ok(())
    }

    fn check_dock(&self, side: Side) -> Result<()> {
        ensure!(
            !matches!(self.drag, Some(Drag::Dock(_) | Drag::Split(..))),
            "Finish the drag in this window first."
        );
        if self.docks.slots[side as usize].active().is_none() {
            bail!(Failure::new(
                Code::Missing,
                format!("The {} dock is empty. See dock list.", side.name())
            ));
        }
        Ok(())
    }

    fn after_resize(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        self.reflow(w, cx);
        self.dock_changed(side);
    }

    pub(in crate::tabs) fn dock_items(&self, side: Side) -> Vec<Item> {
        self.docks.slots[side as usize].items.clone()
    }

    /// Move a view and its stack into the visible tab.
    pub(in crate::tabs) fn unpin_view(
        &mut self,
        item: &Item,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let Some(side) = self.docks.edge(item) else {
            bail!(Failure::usage(format!("{} is not in a dock.", item.name())));
        };
        self.docks.slots[side as usize].select(item.clone());
        self.unpin(side, w, cx);
        Ok(())
    }

    pub(in crate::tabs) fn pin_view(
        &mut self,
        item: &Item,
        side: Option<Side>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if let Some(now) = self.docks.edge(item) {
            ensure!(
                side.is_none_or(|side| side == now),
                Failure::usage(format!(
                    "{} is already in the {} dock. Use dock move.",
                    item.name(),
                    now.name()
                ))
            );
            return Ok(());
        }
        let key = self
            .tool_id(item)
            .ok_or_else(|| Failure::missing("This view was closed."))?;
        let side = side.unwrap_or_else(|| self.pin_side(key, item));
        self.pin_tool(key, side, w, cx);
        Ok(())
    }

    /// A view for `show`: the open one or a new one of this kind.
    pub(in crate::tabs) fn view_to_show(&self, name: &str) -> Result<Item> {
        match self.view_named(name) {
            Err(e) if e.downcast_ref::<Failure>().map(|f| f.code) == Some(Code::Missing) => {
                Ok(match name {
                    "files" => Item::Builtin(Kind::Files, 0).fresh(),
                    "editor" => Item::Builtin(Kind::Editor, 0).fresh(),
                    "git" => Item::Builtin(Kind::Git, 0).fresh(),
                    "sessions" => Item::Sessions(0),
                    _ => return Err(e),
                })
            }
            result => result,
        }
    }
}
