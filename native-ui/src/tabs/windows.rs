//! Open a desktop before moving its contents. A failed window creation
//! leaves the source layout and all live connections untouched.
use super::{
    Client, Group, Panel, Placement, Tabs,
    board::{Luggage, Moving},
    child_window::centered,
    control::Launch,
    cross_window::Landing,
    docks::Item,
    pane_drag::Source,
};
use crate::views::{Follow, Kind};
use gpui::{Context, Entity, Task, Window, WindowBounds, WindowHandle, prelude::*};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

pub(super) enum Open {
    Program(Option<String>, Launch),
    Tool(Item),
    Move(Source, bool),
    /// Folders and files.
    Paths((Vec<PathBuf>, Vec<PathBuf>)),
}

/// A new window. `pane` is the selected pane of what moved there.
pub(super) struct Desktop {
    pub window: WindowHandle<Tabs>,
    pub pane: Option<u64>,
}

type Contents = (
    Vec<(u64, Entity<Client>)>,
    // The last one is the terminal that Files followed.
    Vec<(Item, Entity<crate::views::Views>, Option<Follow>)>,
    Luggage,
);

impl Tabs {
    pub(super) fn new_program_window(
        &mut self,
        reader: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // After a start with only files from Finder, the usual window comes first.
        if cfg!(target_os = "macos") && reader.is_none() && crate::open_main(cx) {
            return;
        }
        self.open_desktop(Open::Program(reader, Launch::default()), w, cx);
    }
    pub(super) fn new_tool_window(&mut self, item: Item, w: &mut Window, cx: &mut Context<Self>) {
        self.open_desktop(Open::Tool(item), w, cx);
    }
    pub(super) fn detach_window(
        &mut self,
        source: Source,
        whole: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_desktop(Open::Move(source, whole), w, cx);
    }

    pub(super) fn open_desktop(&mut self, action: Open, w: &mut Window, cx: &mut Context<Self>) {
        self.close_launcher(w, cx);
        cx.notify();
        if !self.can_move_view(cx) {
            return;
        }
        let task = self.new_desktop(action, true, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            if let Err(e) = task.await {
                let _ = this.update_in(cx, |t, w, cx| {
                    t.present(Panel::ViewError(e.to_string()), w, cx)
                });
            }
        })
        .detach();
    }

    /// Open a window and fill it. The result is `None` if a view could not move
    /// or the user closed the new window at once. The window is gone then.
    /// Dropping the task can leave it empty.
    pub(super) fn new_desktop(
        &mut self,
        mut action: Open,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<Option<Desktop>>> {
        let owner = w.window_handle().downcast::<Tabs>().unwrap();
        let bounds = centered(crate::grid::initial_size(), w, cx);
        let app_id = match gladterm_control::app_id() {
            Ok(id) => id,
            Err(e) => return Task::ready(Err(e.into())),
        };
        let project = self.project_root(cx);
        // The new desktop has no active page. Capture the selected session
        // before opening it so the host can inherit the directory and workspace.
        let route = if let Open::Program(_, launch) = &mut action {
            let origin = launch.origin.get_or_insert_with(|| self.launch_origin(cx));
            origin.route.clone()
        } else {
            self.primary.clone()
        };
        // A window with only a tool can watch the service from the start.
        let instance = self
            .primary_instance
            .clone()
            .filter(|_| route == self.primary);
        let follow = matches!(action, Open::Tool(Item::Builtin(Kind::Files, _)))
            .then(|| self.files_folder(cx).unwrap_or_default());
        let mut options = crate::desktop_options(
            app_id,
            (
                WindowBounds::Windowed(bounds),
                crate::platform::window::screen(w, cx),
            ),
            cx,
        );
        options.focus = focus;
        let task = cx.open_window(options, move |w, cx| {
            cx.new(|cx| {
                let mut tabs = Self::blank(route, project, true, w, cx);
                tabs.primary_instance = instance;
                tabs
            })
        });
        cx.spawn(async move |_, cx| {
            let child = task.await?;
            let opened = child.update(cx, |dest, w, cx| {
                let mut pane = None;
                match action {
                    Open::Program(reader, launch) => dest.connect_with(
                        None,
                        reader.map_or(Placement::Tab, Placement::Chat),
                        Some(launch),
                        w,
                        cx,
                    ),
                    Open::Tool(item) => {
                        dest.docks.initial_folder = follow;
                        dest.launch_tool(item, None, w, cx);
                    }
                    Open::Paths(sorted) => dest.open_sorted(sorted, Landing::Tab(0), w, cx),
                    Open::Move(src, whole) => {
                        pane = dest.receive_group(owner, src, whole, w, cx);
                        if pane.is_none() {
                            w.remove_window();
                            return None;
                        }
                        dest.select_view(dest.groups[0].selected, w, cx);
                    }
                }
                if focus {
                    w.activate_window();
                }
                Some(Desktop {
                    window: child,
                    pane,
                })
            });
            // The user can close the new window at once.
            Ok(opened.unwrap_or(None))
        })
    }

    pub(super) fn is_vacant(&self) -> bool {
        self.groups.is_empty() && self.docks.slots.iter().all(|slot| slot.active().is_none())
    }

    /// Only the last window shows the start page. Another one closes when its
    /// last tab and dock are gone.
    pub(super) fn close_vacant(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.is_vacant()
            || self.panel.is_some()
            || self.dialog.is_some()
            || !self.kept_drafts.is_empty()
            || self.resume.starting()
        {
            return;
        }
        // Files goes on copying after its pane closes. Closing would cancel that.
        let busy = |pane: &&super::docks::Pane| pane.view.read(cx).busy();
        if let Some(pane) = self.docks.panes.values().find(busy) {
            let view = pane.view.clone();
            cx.observe_in(&view, w, |tabs, view, w, cx| {
                if !view.read(cx).busy() {
                    tabs.close_vacant(w, cx);
                }
            })
            .detach();
            return;
        }
        let this = w.window_handle().window_id();
        let others: Vec<_> = cx
            .windows()
            .iter()
            .filter(|h| h.window_id() != this)
            .filter_map(|h| h.downcast::<Self>())
            .collect();
        if others.is_empty() {
            return;
        }
        if !self.temporary {
            // Another window of the same service now saves its layout on closing.
            // Without one, this window still has to replace the old layout.
            for other in &others {
                let heir = other.update(cx, |tabs, _, _| {
                    let same = tabs.primary == self.primary;
                    if same {
                        tabs.temporary = false;
                        if tabs.primary_instance.is_none() {
                            tabs.primary_instance.clone_from(&self.primary_instance);
                        }
                    }
                    same
                });
                if heir.unwrap_or(false) {
                    self.temporary = true;
                    break;
                }
            }
        }
        if self.should_close(w, cx) {
            // The tab that closed this window can come back in another one.
            let mut closed = self.closed.take();
            for other in others {
                let _ = other.update(cx, |tabs, _, _| {
                    if tabs.primary == self.primary {
                        let open = tabs.items().cloned().collect();
                        tabs.closed.merge(std::mem::take(&mut closed), &open);
                    }
                });
            }
            w.remove_window();
        }
    }

    pub(super) fn receive_group(
        &mut self,
        owner: WindowHandle<Tabs>,
        source: Source,
        whole: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        if !self.can_move_view(cx) || self.dialog.is_some() {
            return None;
        }
        let (clients, panes, messages, background) = owner
            .update(cx, |from, old, cx| {
                let background = whole
                    && matches!(source, Source::View(key)
                    if from.tab_with(key) != Some(from.group));
                let (clients, panes, messages) =
                    from.move_contents(source, whole, old, self, cx)?;
                Some((clients, panes, messages, background))
            })
            .ok()??;
        let moved: Vec<_> = clients.iter().map(|(_, page)| page.clone()).collect();
        for (id, page) in clients {
            let tabs = cx.weak_entity();
            page.update(cx, |p, cx| {
                p.tabs = tabs;
                p.highlight(None, cx); // The old window's search ends with the move.
                p.stop_form(cx);
                p._window_observers = Client::observe_window(w, cx);
                p.listener = Client::listen(p.updates.clone(), w, cx);
            });
            self.attach_client(id, page.clone(), w, cx);
            self.follow_resumed(id, &page, w, cx);
        }
        self.receive_messages(messages, cx);
        for (item, view, last) in panes {
            self.bind_pane(item.clone(), view, w, cx);
            if let Some(pane) = self.docks.panes.get_mut(&item) {
                pane.last_followed = last;
            }
        }
        let _ = owner.update(cx, |from, old, cx| {
            if background {
                // The selected pane stayed put. A dock may own the keyboard.
                from.refresh_layout(old, cx);
                from.update_window_events(old, cx);
            } else {
                from.show(old, cx);
            }
        });
        self.arriving = true;
        cx.notify();
        Self::release_source(owner, moved, w, cx);
        Some(self.groups.last().unwrap().selected)
    }

    /// Close the window the panes came from, but only after they are drawn here.
    fn release_source(
        owner: WindowHandle<Tabs>,
        moved: Vec<Entity<Client>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.on_next_frame(w, move |tabs, w, cx| {
            if tabs.arriving {
                Self::release_source(owner, moved, w, cx);
            } else {
                tabs.keep_typing(&moved, w, cx);
                // Later, because the old window hands its duties to this one.
                let _ = owner.update(cx, |from, old, cx| {
                    from.take_focus_back(&moved, old, cx);
                    cx.defer_in(old, Self::close_vacant);
                });
            }
        });
    }

    /// Events of a moved page ran in its old window until the first frame here.
    /// If one opened the composer meanwhile, that window gave it the focus. This
    /// one then still has the focus of the page as a whole, which takes no text.
    fn keep_typing(&self, moved: &[Entity<Client>], w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, page)) = self.active_page() else {
            return;
        };
        if moved.contains(page) {
            page.clone().update(cx, |page, cx| {
                if page.focus.is_focused(w) && page.conversation.visible() {
                    page.conversation.focus_input(w, cx);
                }
            });
        }
    }

    /// The other side of `keep_typing`: here the focus went to a page that left.
    fn take_focus_back(
        &mut self,
        moved: &[Entity<Client>],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let gone = moved.iter().any(|page| {
            let page = page.read(cx);
            page.focus.is_focused(w)
                || page.conversation.focus().is_focused(w)
                || page.conversation.text_focused(w, cx)
        });
        if gone {
            match self.groups.get(self.group) {
                Some(group) => self.select_view(group.selected, w, cx),
                None => w.focus(&self.panel_focus, cx),
            }
        }
    }

    fn move_contents(
        &mut self,
        source: Source,
        whole: bool,
        old: &mut Window,
        dest: &mut Self,
        cx: &mut Context<Self>,
    ) -> Option<Contents> {
        if !self.can_move_view(cx) || self.dialog.is_some() {
            return None;
        }
        let (mut group, pinned) = match source {
            Source::Pinned(item) => {
                let side = self.docks.edge(&item)?;
                (Group::new(self.next_key + 1), Some((side, item)))
            }
            Source::View(id) => {
                let group = self.groups.iter().find(|g| g.tree.contains(id))?;
                (if whole { group.clone() } else { Group::new(id) }, None)
            }
        };
        let mut keys = HashSet::new();
        group.tree.for_each_pane(&mut |id| {
            keys.insert(id);
        });
        // can_move_view checks the active tab. A background tab can move too.
        if self
            .pages
            .iter()
            .any(|(id, page)| keys.contains(id) && page.read(cx).sending())
        {
            return None;
        }
        let tools = self
            .tools
            .iter()
            .filter(|(k, _)| keys.contains(k))
            .map(|(_, i)| i)
            .chain(pinned.iter().map(|(_, i)| i));
        if tools.clone().any(|item| match item {
            Item::Sessions(_) => false,
            // A window has one view of each host.
            Item::Host(_, host) => dest.view_of_host(host).is_some(),
            _ => dest.docks.edge(item).is_some() || dest.tool_id(item).is_some(),
        }) {
            return None;
        }
        if tools.clone().any(|item| self.resume.starts(item))
            || tools
                .filter_map(|item| self.docks.panes.get(item))
                .any(|pane| pane.view.read(cx).editor_saving() || pane.view.read(cx).busy())
            || self
                .pages
                .iter()
                .any(|(id, page)| keys.contains(id) && page.read(cx).unconfirmed())
        {
            self.present(
                Panel::ViewError(
                    "Wait for the current operation to finish, then move the pane again.".into(),
                ),
                old,
                cx,
            );
            return None;
        }
        // A key is local to one window. Remap the entire tree, including
        // inactive stack members, before exposing any of it to the destination.
        let mut ids = HashMap::new();
        group.tree.for_each_pane(&mut |id| {
            dest.next_key += 1;
            ids.insert(id, dest.next_key);
        });
        let mut clients = Vec::new();
        for (id, page) in self.pages.extract_if(.., |(id, _)| keys.contains(id)) {
            page.update(cx, |p, cx| p.hide(old, cx));
            clients.push((ids[&id], page));
        }
        let terminals = clients.iter().map(|(id, page)| {
            let view = &page.read(cx).view;
            ((view.instance.clone(), view.id), *id)
        });
        let messages = self.release_messages(&Moving {
            panes: &ids,
            terminals: terminals.collect(),
        });
        let mut panes = Vec::new();
        let mut moved = Vec::new();
        if let Some((side, item)) = pinned {
            self.docks.slots[side as usize].remove(&item);
            moved.push((group.selected, item));
        }
        for &id in &keys {
            if let Some(item) = self.tools.remove(&id) {
                self.resume.hand_over(&item, &mut dest.resume);
                moved.push((id, item));
            }
        }
        for (id, mut item) in moved {
            if let Some(pane) = self.docks.panes.remove(&item) {
                panes.push((item.clone(), pane.view, pane.last_followed));
            }
            if let Item::Plugin(name) = &item
                && let Some(view) = self.docks.plugins.remove(name)
            {
                dest.docks.plugins.insert(name.clone(), view);
            }
            if let Item::Host(id, _) = &item
                && let Some(view) = self.docks.hosts.remove(id)
            {
                dest.docks.hosts.insert(*id, view);
            }
            if matches!(item, Item::Sessions(_))
                && (dest.docks.edge(&item).is_some() || dest.tool_id(&item).is_some())
            {
                item = item.fresh();
            }
            dest.tools.insert(ids[&id], item);
        }
        group.remap(&ids);
        self.last_terminal = self.last_terminal.filter(|id| !keys.contains(id));
        // The destination closes this window if nothing is left in it.
        self.vacant = true;
        self.remove_pages(&keys, old, cx);
        if dest.primary_instance.is_none() && dest.primary == self.primary {
            dest.primary_instance.clone_from(&self.primary_instance);
        }
        dest.groups.push(group);
        Some((clients, panes, messages))
    }
}
