//! Open a desktop before moving its contents. A failed window creation
//! leaves the source layout and all live connections untouched.
use super::{
    Client, Group, Panel, Placement, Tabs, control::Launch, docks::Item, pane_drag::Source,
};
use crate::views::Kind;
use gpui::{Bounds, Context, Window, WindowBounds, prelude::*};
use std::collections::HashSet;

enum Open {
    Program(Option<String>),
    Tool(Item),
    Move(Source, bool),
}

type Contents = (
    Vec<(u64, gpui::Entity<Client>)>,
    Option<gpui::Entity<crate::views::Views>>,
);

impl Tabs {
    pub(super) fn new_program_window(
        &mut self,
        reader: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_desktop(Open::Program(reader), w, cx);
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

    fn open_desktop(&mut self, action: Open, w: &mut Window, cx: &mut Context<Self>) {
        self.launcher = Default::default();
        cx.notify();
        if !self.can_move_view(cx) {
            return;
        }
        let owner = w.window_handle().downcast::<Tabs>().unwrap();
        let mut bounds = Bounds::centered_at(w.bounds().center(), crate::grid::initial_size());
        if let Some(display) = w.display(cx) {
            let area = display.visible_bounds();
            bounds.size = bounds.size.min(&area.size);
            bounds.origin = bounds.origin.clamp(
                &area.origin,
                &gpui::point(
                    area.right() - bounds.size.width,
                    area.bottom() - bounds.size.height,
                ),
            );
        }
        let app_id = match gladterm_control::app_id() {
            Ok(id) => id,
            Err(e) => return self.present(Panel::ViewError(e.to_string()), w, cx),
        };
        let project = self.docks.views.as_ref().map_or_else(
            || self.docks.project.clone(),
            |v| v.read(cx).root().to_owned(),
        );
        // The new desktop has no active page. Capture the selected session
        // before opening it so the host can inherit the directory and workspace.
        let origin = matches!(action, Open::Program(_)).then(|| self.launch_origin(cx));
        let route = origin.as_ref().map_or(&self.primary, |o| &o.route).clone();
        let link = self
            .active_page()
            .filter(|(_, page)| self.launchers.is_some() && page.read(cx).route.host().is_none())
            .map(|(id, page)| (*id, page.downgrade()));
        let options = crate::desktop_options(app_id, WindowBounds::Windowed(bounds), cx);
        let task = cx.open_window(options, move |w, cx| {
            cx.new(|cx| Self::blank(route, project, true, w, cx))
        });
        cx.spawn_in(w, async move |this, cx| {
            let child = match task.await {
                Ok(child) => child,
                Err(e) => {
                    let _ = this.update_in(cx, |t, w, cx| {
                        t.present(Panel::ViewError(e.to_string()), w, cx)
                    });
                    return;
                }
            };
            let _ = child.update(cx, |dest, w, cx| {
                match action {
                    Open::Program(reader) => dest.connect_with(
                        None,
                        reader.map_or(Placement::Tab, Placement::Chat),
                        Some(Launch {
                            origin,
                            ..Default::default()
                        }),
                        w,
                        cx,
                    ),
                    Open::Tool(item) => {
                        if item == Item::Builtin(Kind::Files)
                            && let Some((id, page)) = link
                        {
                            dest.next_key = id;
                            dest.docks.linked = Some((id, page));
                            dest.docks.initial_folder = Some(crate::views::Follow::Session(id));
                        } else {
                            dest.prepare_files(&item, cx);
                        }
                        dest.launch_tool(item, None, w, cx);
                    }
                    Open::Move(src, whole) => {
                        let Ok(Some((clients, editor))) = owner.update(cx, |from, old, cx| {
                            from.move_contents(src, whole, old, dest, cx)
                        }) else {
                            w.remove_window();
                            return;
                        };
                        for (id, page) in clients {
                            let tabs = cx.weak_entity();
                            page.update(cx, |p, cx| {
                                p.tabs = tabs;
                                p._window_observers = Client::observe_window(w, cx);
                                p.listener = Client::listen(p.updates.clone(), w, cx);
                            });
                            dest.attach_client(id, page, w, cx);
                        }
                        if let Some(source) = editor {
                            let views = dest.ensure_views(w, cx);
                            source.update(cx, |old, cx| {
                                views.update(cx, |v, cx| v.take_editor(old, cx));
                                old.clear_moved_file(cx);
                            });
                        }
                        let _ = owner.update(cx, |from, old, cx| from.show(old, cx));
                        dest.select_view(dest.groups[0].selected, w, cx);
                    }
                }
                w.activate_window();
            });
        })
        .detach();
    }

    fn move_contents(
        &mut self,
        source: Source,
        whole: bool,
        old: &mut Window,
        dest: &mut Self,
        cx: &mut Context<Self>,
    ) -> Option<Contents> {
        if !self.can_move_view(cx) {
            return None;
        }
        let (group, pinned) = match source {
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
        let tools = self
            .tools
            .iter()
            .filter(|(k, _)| keys.contains(k))
            .map(|(_, i)| i)
            .chain(pinned.iter().map(|(_, i)| i));
        let editor = tools.clone().any(|t| *t == Item::Builtin(Kind::Editor));
        if let Some(views) = &self.docks.views
            && (editor && views.read(cx).editor_saving()
                || views.read(cx).busy() && tools.clone().any(|v| matches!(v, Item::Builtin(_))))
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
        if let Some(v) = &self.docks.views {
            use crate::views::Follow;
            let files_moving = tools.clone().any(|t| *t == Item::Builtin(Kind::Files));
            let mode = v.read(cx).follow;
            // Either side of the Files/terminal pair can move. Keep following
            // across windows without extending the lifetime of the shell.
            if let Follow::Session(key) = mode
                && files_moving != keys.contains(&key)
            {
                let link = self
                    .pages
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, p)| (key, p.downgrade()))
                    .or_else(|| self.docks.linked.clone());
                if files_moving {
                    dest.docks.linked = link;
                } else {
                    self.docks.linked = link;
                }
            }
            if files_moving && mode != Follow::Fixed {
                dest.docks.initial_folder = Some(mode);
            }
        }
        let mut clients = Vec::new();
        for (id, page) in self.pages.extract_if(.., |(id, _)| keys.contains(id)) {
            page.update(cx, |p, cx| p.hide(old, cx));
            clients.push((id, page));
        }
        if let Some((side, item)) = pinned {
            self.docks.slots[side as usize].remove(&item);
            dest.tools.insert(group.selected, item);
        }
        for id in &keys {
            if let Some(item) = self.tools.remove(id) {
                dest.tools.insert(*id, item);
            }
        }
        for item in dest.tools.values() {
            if let Item::Plugin(name) = item
                && let Some(view) = self.docks.plugins.remove(name)
            {
                dest.docks.plugins.insert(name.clone(), view);
            }
        }
        self.last_terminal = self.last_terminal.filter(|id| !keys.contains(id));
        self.remove_pages(&keys, old, cx);
        dest.next_key = self.next_key.max(group.selected);
        dest.primary_instance = self.primary_instance.clone();
        dest.groups.push(group);
        Some((clients, self.docks.views.clone().filter(|_| editor)))
    }
}
