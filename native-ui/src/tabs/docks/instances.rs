//! A tool is identified independently of its current tab, dock or window.
use super::{Cd, CloseDocument, Dock, Item, Kind, Pane, ReturnFocus, Tabs, Views};
use crate::{
    tabs::search_window::Request,
    views::{Follow, Open, OpenFile, ShowInFiles, instances, project::Choice},
};
use gpui::{App, Context, Entity, Window, prelude::*};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT: AtomicU64 = AtomicU64::new(4);

impl Item {
    pub(in crate::tabs) fn fresh(&self) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        match self {
            Self::Sessions(_) => Self::Sessions(id),
            Self::Builtin(k, _) => Self::Builtin(*k, id),
            Self::Host(_, host) => Self::Host(id, host.clone()),
            _ => self.clone(),
        }
    }

    pub(in crate::tabs) fn agent(saved: crate::tabs::resume::Sleeping) -> Self {
        Self::Agent(NEXT.fetch_add(1, Ordering::Relaxed), Arc::new(saved))
    }

    pub(in crate::tabs) fn id(&self) -> u64 {
        match self {
            Self::Sessions(id) | Self::Builtin(_, id) | Self::Agent(id, _) | Self::Host(id, _) => {
                *id
            }
            _ => 0,
        }
    }

    pub(in crate::tabs) fn reserve_id(&self) {
        NEXT.fetch_max(self.id().saturating_add(1), Ordering::Relaxed);
    }

    pub(in crate::tabs) fn caption(&self, cx: &App) -> String {
        if let Self::Agent(_, saved) = self {
            return saved.caption();
        }
        let mut label = self.title();
        if matches!(self, Self::Builtin(..))
            && let Some(n) = self.tab_text(cx)
        {
            label.push_str(&format!(" {n}"));
        }
        label
    }

    /// What a small tab shows beside the icon. Its tooltip has the caption.
    pub(in crate::tabs) fn tab_text(&self, cx: &App) -> Option<String> {
        match self {
            Self::Agent(_, saved) => Some(saved.caption()),
            Self::Builtin(kind, id) => instances::number(*kind, *id, cx).map(|n| n.to_string()),
            // All of them have the same icon.
            Self::Plugin(..) | Self::Host(..) => Some(self.title()),
            _ => None,
        }
    }
}

impl Tabs {
    pub(in crate::tabs) fn items(&self) -> impl Iterator<Item = &Item> {
        self.docks
            .slots
            .iter()
            .flat_map(|s| &s.items)
            .chain(self.tools.values())
    }

    fn recent(&self) -> impl Iterator<Item = &Item> {
        self.docks
            .recent
            .iter()
            .rev()
            .filter(|it| self.docks.edge(it).is_some() || self.tools.values().any(|v| v == *it))
            .chain(self.items())
    }

    pub(super) fn existing(&self, kind: Kind) -> Option<Item> {
        self.recent()
            .find(|i| matches!(i,Item::Builtin(k,_) if *k==kind))
            .cloned()
    }

    /// Files, Editor or Git views of this window, the most recent one first.
    pub(in crate::tabs) fn views_of(&self, kind: Kind) -> Vec<Item> {
        let mut found: Vec<Item> = Vec::new();
        for item in self.recent() {
            if matches!(item, Item::Builtin(k, _) if *k == kind) && !found.contains(item) {
                found.push(item.clone());
            }
        }
        found
    }

    /// Add a view for a command. It waits behind the shown tool of its dock.
    pub(in crate::tabs) fn add_behind(
        &mut self,
        kind: Kind,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Item {
        let item = Item::Builtin(kind, 0).fresh();
        let side = item.edge();
        let slot = &mut self.docks.slots[side as usize];
        let shown = slot.shown();
        slot.add(item.clone());
        shown.into_iter().for_each(|item| slot.select(item));
        self.refresh_layout(w, cx);
        cx.notify();
        item
    }

    /// A Files view outside of the layout for one change of files. It closes
    /// when the change ends.
    pub(in crate::tabs) fn worker_view(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Views> {
        let root = self.project_root(cx);
        let view = cx.new(|cx| Views::new(Kind::Files, root, None, cx));
        self.bind_pane(Item::Builtin(Kind::Files, 0).fresh(), view.clone(), w, cx);
        view
    }

    pub(in crate::tabs) fn builtin(&self, kind: Kind) -> Item {
        self.existing(kind)
            .unwrap_or_else(|| Item::Builtin(kind, 0).fresh())
    }

    pub(in crate::tabs) fn session_item(&self) -> Item {
        self.recent()
            .find(|i| matches!(i, Item::Sessions(_)))
            .cloned()
            .unwrap_or(Item::Sessions(0))
    }

    // The pane that session commands act on, when one is open.
    pub(in crate::tabs) fn session_pane(&self) -> Option<u64> {
        self.recent().find_map(|i| match i {
            Item::Sessions(id) => Some(*id),
            _ => None,
        })
    }

    pub(in crate::tabs) fn session_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.items().filter_map(|i| {
            if let Item::Sessions(id) = i {
                Some(*id)
            } else {
                None
            }
        })
    }

    pub(in crate::tabs) fn touch_tool(&mut self, item: &Item) {
        self.docks.recent.retain(|i| i != item);
        self.docks.recent.push(item.clone());
    }

    pub(in crate::tabs) fn activate_tool(&mut self, item: &Item, cx: &mut Context<Self>) {
        let changed = matches!(item, Item::Builtin(Kind::Files, _))
            && self.existing(Kind::Files).as_ref() != Some(item);
        self.touch_tool(item);
        if changed {
            self.sync_folder_sources(cx);
        }
        match item {
            Item::Sessions(id) => self.sessions.activate(*id, cx),
            Item::Builtin(Kind::Editor, id) => instances::used_editor(*id, cx),
            _ => {}
        }
    }

    pub(in crate::tabs) fn project_root(&self, cx: &App) -> PathBuf {
        self.existing(Kind::Files)
            .and_then(|i| self.docks.panes.get(&i))
            .map_or_else(
                || self.docks.project.clone(),
                |p| p.view.read(cx).root().to_owned(),
            )
    }

    /// What the Files pane shown last follows, and its folder.
    pub(in crate::tabs) fn files_scope(&self, cx: &App) -> (Follow, PathBuf) {
        let pane = self.existing(Kind::Files);
        if let Some(pane) = pane.and_then(|i| self.docks.panes.get(&i)) {
            let view = pane.view.read(cx);
            return (view.follow.clone(), view.root().to_owned());
        }
        match &self.docks.closed {
            Some(closed) => (closed.follow.clone(), closed.root.clone()),
            None => (Follow::Fixed, self.project_root(cx)),
        }
    }

    pub(in crate::tabs) fn editor(&self, item: &Item) -> Option<Entity<Views>> {
        if !matches!(item, Item::Builtin(Kind::Editor, _)) {
            return None;
        }
        self.docks.panes.get(item).map(|p| p.view.clone())
    }

    pub(in crate::tabs) fn focused_views(&self, w: &Window, cx: &App) -> Option<Entity<Views>> {
        let item = self.focused_tool(w, cx)?;
        self.docks.panes.get(&item).map(|p| p.view.clone())
    }

    pub(in crate::tabs) fn editors(&self) -> Vec<Entity<Views>> {
        self.items().filter_map(|i| self.editor(i)).collect()
    }

    pub(in crate::tabs) fn editor_item(&self, view: &Entity<Views>) -> Option<Item> {
        self.docks
            .panes
            .iter()
            .find_map(|(i, p)| (p.view == *view).then(|| i.clone()))
    }

    pub(in crate::tabs) fn ensure_views(
        &mut self,
        kind: Kind,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Views> {
        let item = self.builtin(kind);
        if !self.docks.panes.contains_key(&item) {
            self.open_tool(item.clone(), w, cx);
        }
        self.docks.panes[&item].view.clone()
    }

    /// What a new Files pane follows, unless the user picked something else. It
    /// goes along with the terminals beside it. In a tab or window of its own it
    /// has none there and stays with the one it was opened from.
    fn first_follow(&self, item: &Item, mode: Option<&Follow>, cx: &App) -> Follow {
        let here = self.docks.edge(item).is_some()
            || self.tool_id(item).is_some_and(|key| {
                let group = self.groups.get(self.group);
                group.is_some_and(|group| group.tree.contains(key))
            });
        let beside = self
            .file_terminal()
            .filter(|_| here)
            .map(|(_, page)| page.read(cx))
            .filter(|page| page.route.host().is_none() && self.launchers.is_some())
            .map(|page| Follow::session(&page.view));
        match mode {
            // A project was chosen in Git while no Files pane was open.
            _ if here && self.docks.chosen.is_some() => Follow::Fixed,
            Some(mode) if beside.as_ref() != Some(mode) => mode.clone(),
            Some(_) => Follow::Active,
            None => match &self.docks.closed {
                Some(closed) => closed.follow.clone(),
                _ if beside.is_some() => Follow::Active,
                _ => Follow::Fixed,
            },
        }
    }

    pub(super) fn create_pane(&mut self, item: Item, w: &mut Window, cx: &mut Context<Self>) {
        let Item::Builtin(kind, id) = item else {
            return;
        };
        let mut saved = self.docks.reopen.remove(&id);
        let mode = (kind == Kind::Files)
            .then(|| self.docks.initial_folder.take())
            .flatten();
        let new = kind == Kind::Files && saved.is_none();
        let follow = if new {
            self.first_follow(&item, mode.as_ref(), cx)
        } else {
            Follow::Fixed
        };
        let closed = match &mut saved {
            Some(saved) => {
                if kind == Kind::Files {
                    self.docks.closed = None;
                }
                saved.closed.take()
            }
            None if new && mode.is_none() => self.docks.closed.take(),
            None => None,
        };
        let root = if let Some(closed) = &closed {
            closed.root.clone()
        } else if let Some(saved) = &saved {
            saved.root.clone()
        } else if mode == Some(Follow::Fixed) {
            crate::platform::files::root()
        } else {
            self.project_root(cx)
        };
        if saved.is_none() {
            self.closed.opened(kind, &root);
        }
        let local = (self.launchers.is_some() && self.primary.host().is_none())
            .then(|| self.primary.path().to_owned());
        let file = self
            .existing(Kind::Editor)
            .and_then(|i| self.editor(&i))
            .and_then(|v| v.read(cx).file().map(PathBuf::from));
        let view = cx.new(|cx| {
            let mut view = Views::new(kind, root, local, cx);
            if let Some(closed) = &closed {
                view.restore_folders(closed.expanded.clone());
                view.follow = closed.follow.clone();
            }
            if new {
                view.follow = follow;
            }
            if let Some(saved) = saved {
                view.editor_target = saved.editor;
                if let Some(look) = saved.look {
                    view.look = look;
                }
                if kind == Kind::Editor
                    && let Some(path) = saved.file
                {
                    view.restore_file(path, cx);
                    view.restore_documents(saved.files, cx);
                } else if kind == Kind::Git {
                    view.git_file(saved.file, cx);
                }
            } else if kind == Kind::Git {
                view.git_file(file, cx);
            }
            view
        });
        self.bind_pane(item.clone(), view, w, cx);
        if let Some(closed) = closed {
            self.docks.panes.get_mut(&item).unwrap().last_followed = closed.last_followed;
        }
    }

    pub(in crate::tabs) fn bind_pane(
        &mut self,
        item: Item,
        view: Entity<Views>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Item::Builtin(kind, id) = item else {
            return;
        };
        let owner = w.window_handle().downcast::<Tabs>().unwrap();
        view.update(cx, |_, cx| instances::register(kind, id, owner, cx));
        let source = item.clone();
        let mut subscriptions = vec![
            cx.observe(&view, move |t, v, cx| {
                if kind == Kind::Files
                    && !v.read(cx).busy()
                    && t.docks.edge(&source).is_none()
                    && t.tool_id(&source).is_none()
                {
                    t.docks.panes.remove(&source);
                    return;
                }
                if kind != Kind::Editor {
                    t.sync_follow(&source, &v, cx);
                    t.link_projects(cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&view, w, |tabs, _, _: &ReturnFocus, w, cx| {
                if tabs.panel.is_none() {
                    tabs.show(w, cx);
                    // Only Escape comes here. Its repeats are not for the terminal.
                    tabs.swallow_held = true;
                }
            }),
            cx.subscribe_in(&view, w, |tabs, view, k: &Kind, w, cx| {
                if tabs.panel.is_some() {
                    return;
                }
                let editor = tabs.editor_item(view);
                tabs.open_tool(editor.unwrap_or_else(|| tabs.builtin(*k)), w, cx);
            }),
        ];
        if kind != Kind::Editor {
            let source = item.clone();
            subscriptions.push(cx.subscribe(&view, move |tabs, view, choice: &Choice, cx| {
                tabs.choose_project(&source, &view, choice.clone(), cx);
            }));
        }
        if kind == Kind::Files {
            subscriptions.push(cx.subscribe_in(&view, w, |tabs, _, cd: &Cd, w, cx| {
                tabs.change_terminal_directory(&cd.0, w, cx)
            }));
            subscriptions.push(
                cx.subscribe_in(&view, w, |tabs, view, file: &OpenFile, w, cx| {
                    if tabs.panel.is_none() {
                        let target = view.read(cx).editor_target;
                        let files = tabs.editor_item(view).filter(|_| file.how == Open::Preview);
                        tabs.route_file(target, files, file.clone(), w, cx);
                    }
                }),
            );
        }
        if kind == Kind::Editor {
            subscriptions.push(
                cx.subscribe_in(&view, w, |tabs, _, file: &ShowInFiles, w, cx| {
                    if tabs.panel.is_none() && !tabs.tool_composing(cx) {
                        tabs.show_in_files(file.0.clone(), w, cx);
                    }
                }),
            );
            subscriptions.push(cx.subscribe_in(
                &view,
                w,
                |tabs, view, _: &CloseDocument, w, cx| {
                    if tabs.panel.is_none() {
                        let editor = view.clone();
                        let document = view.read(cx).current_document();
                        tabs.ask_save_document(view, w, cx, move |tabs, w, cx| {
                            editor.update(cx, |v, cx| {
                                v.select_buffer(&document, cx);
                                if v.current_document() == document {
                                    v.close_document(cx);
                                }
                            });
                            if let Some(item) = tabs.editor_item(&editor) {
                                tabs.open_tool(item, w, cx);
                            }
                        });
                    }
                },
            ));
        }
        subscriptions.push(cx.subscribe_in(
            &view,
            w,
            |tabs, _, file: &crate::views::Related, w, cx| {
                if tabs.panel.is_none() {
                    tabs.open_search(Request::Related(file.0.clone()), w, cx);
                }
            },
        ));
        let focus = cx.focus_handle();
        let pane = focus.clone();
        let panel = view.downgrade();
        // Another folder or repository can remove the field that has the keyboard.
        subscriptions.push(cx.on_focus_out(&focus, w, move |_, out, w, cx| {
            let gone = w
                .focused(cx)
                .is_some_and(|focus| out.blurred == focus && !focus.is_rendered(w));
            let _ = panel.update(cx, |view, cx| view.close_folders(cx));
            // On the bars the next button follows, see `tabs::bars`.
            if gone && pane.is_rendered(w) && !crate::button::walking(w, cx) {
                w.focus(&pane, cx);
            }
        }));
        view.update(cx, |view, _| view.pane_focus = Some(focus.clone()));
        self.docks.panes.insert(
            item,
            Pane {
                view,
                focus,
                following: None,
                last_followed: None,
                _subscriptions: subscriptions,
            },
        );
    }

    /// Open the folder menu of Files or Git, whichever is in view and was
    /// used last. Files opens when the window has neither.
    pub(in crate::tabs) fn show_projects(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let has_list = |item: &Item| matches!(item, Item::Builtin(Kind::Files | Kind::Git, _));
        let shown = self.focused_tool(w, cx).filter(has_list).or_else(|| {
            self.recent()
                .find(|item| has_list(item) && self.tool_visible(item))
                .cloned()
        });
        if let Some(pane) = shown.and_then(|item| self.docks.panes.get(&item)) {
            let view = pane.view.clone();
            return view.update(cx, |v, cx| v.open_folders(w, cx));
        }
        let item = self
            .existing(Kind::Files)
            .or_else(|| self.existing(Kind::Git))
            .unwrap_or_else(|| self.builtin(Kind::Files));
        self.open_tool(item.clone(), w, cx);
        // The menu lies beside the folder row, which the next frame draws.
        cx.on_next_frame(w, move |_, w, cx| {
            cx.on_next_frame(w, move |tabs, w, cx| {
                if tabs.panel.is_none()
                    && tabs.tool_visible(&item)
                    && let Some(pane) = tabs.docks.panes.get(&item)
                {
                    let view = pane.view.clone();
                    view.update(cx, |v, cx| v.open_folders(w, cx));
                }
            });
        });
    }

    /// For the file of Editor or the folder of Files, whichever is in view and was
    /// used last. Files opens when the window has neither.
    pub(in crate::tabs) fn toggle_bookmark(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        let has_button = |item: &Item| matches!(item, Item::Builtin(Kind::Files | Kind::Editor, _));
        let shown = self.focused_tool(w, cx).filter(has_button).or_else(|| {
            self.recent()
                .find(|item| has_button(item) && self.tool_visible(item))
                .cloned()
        });
        let Some(pane) = shown.and_then(|item| self.docks.panes.get(&item)) else {
            // The user has to see the folder first.
            self.open_tool(self.builtin(Kind::Files), w, cx);
            return Ok(());
        };
        let done = pane.view.update(cx, |v, cx| v.toggle_bookmark(w, cx));
        done.then_some(())
            .ok_or("Open a text file in the Editor first")
    }

    /// The Files pane that shows something the user asked for.
    pub(super) fn shown_files(&self) -> Item {
        self.recent()
            .find(|item| matches!(item, Item::Builtin(Kind::Files, _)) && self.tool_visible(item))
            .cloned()
            .unwrap_or_else(|| self.builtin(Kind::Files))
    }

    /// The Editor of this window that has the file open.
    pub(in crate::tabs) fn editor_with(&self, path: &std::path::Path, cx: &App) -> Option<Item> {
        self.views_of(Kind::Editor).into_iter().find(|item| {
            let pane = self.docks.panes.get(item);
            pane.is_some_and(|pane| pane.view.read(cx).has_document(path))
        })
    }

    fn show_in_files(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        self.show_file_in(self.shown_files(), path, w, cx);
    }

    /// An archive in Chat has nothing to show in Editor.
    pub(in crate::tabs) fn open_chat_archive(
        &mut self,
        path: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_file_in(self.free_files(cx), path, w, cx);
    }

    fn show_file_in(&mut self, files: Item, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        // A link can take a moment. The user can type elsewhere by then.
        let pane = self.docks.panes.get(&files);
        if pane.is_some_and(|pane| pane.view.read(cx).check_writing(w, cx).is_err()) {
            return;
        }
        self.files_at_path(files, w, cx)
            .update(cx, |v, cx| v.show_file(path, cx));
    }

    /// Files for a path that somebody asked for. A pane that comes into view for
    /// it would otherwise go to the folder of a terminal instead.
    pub(in crate::tabs) fn files_at_path(
        &mut self,
        files: Item,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Views> {
        let hidden = !self.tool_visible(&files);
        // A held Enter on a link must not press or type anything here, nor in
        // the Editor that can open next.
        self.swallow_held = true;
        self.open_tool(files.clone(), w, cx);
        let view = self.docks.panes[&files].view.clone();
        if hidden {
            view.update(cx, |v, cx| v.pin_directory(cx));
        }
        view
    }

    /// The Files pane for a path in Chat. Never pin one that is following a
    /// terminal or interrupt a move, an address edit, or an unfinished
    /// composition.
    fn free_files(&self, cx: &App) -> Item {
        self.recent()
            .find(|item| {
                matches!(item, Item::Builtin(Kind::Files, _))
                    && self
                        .docks
                        .panes
                        .get(*item)
                        .is_some_and(|p| p.view.read(cx).can_reveal_path(cx))
            })
            .cloned()
            .unwrap_or_else(|| Item::Builtin(Kind::Files, 0).fresh())
    }

    pub(in crate::tabs) fn open_chat_path(
        &mut self,
        path: PathBuf,
        line: usize,
        column: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = self.free_files(cx);
        self.files_at_path(files, w, cx)
            .update(cx, |v, cx| v.reveal_path(path, line, column, cx));
    }

    fn route_file(
        &mut self,
        target: Option<u64>,
        files: Option<Item>,
        file: OpenFile,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if file.location.is_some() {
            // A Chat link stays in this window. Prefer the actual unsaved
            // buffer over a second copy of its file in another Editor.
            let editor = self
                .recent()
                .find(|item| {
                    self.editor(item).is_some_and(|v| {
                        v.read(cx)
                            .dirty_documents(cx)
                            .any(|(path, _)| path == file.path)
                    })
                })
                .cloned()
                .unwrap_or_else(|| self.builtin(Kind::Editor));
            return self.receive_file(editor, None, file, w, cx);
        }
        self.file_opened(&file.path, cx);
        let editor = if let Some((id, window)) = instances::target(target, cx) {
            let item = Item::Builtin(Kind::Editor, id);
            if window.window_id() != w.window_handle().window_id() {
                // A preview leaves the keyboard in the window with Files.
                let preview = file.how == Open::Preview;
                let _ = window.update(cx, |tabs, w, cx| {
                    if tabs.panel.is_none() && tabs.dialog.is_none() && tabs.editor(&item).is_some()
                    {
                        tabs.receive_file(item, None, file, w, cx);
                    }
                    if !preview {
                        w.activate_window();
                    }
                });
                return;
            }
            item
        } else {
            self.builtin(Kind::Editor)
        };
        self.receive_file(editor, files, file, w, cx);
    }

    /// Whether showing `tool` would hide `files` behind it or in another tab.
    fn covers(&self, tool: &Item, files: &Item) -> bool {
        match (self.docks.edge(tool), self.docks.edge(files)) {
            (Some(a), Some(b)) if a == b => {
                let slot = &self.docks.slots[a as usize];
                slot.members(slot.index(tool)).contains(&files)
            }
            (None, None) => {
                let (Some(tool), Some(files)) = (self.tool_id(tool), self.tool_id(files)) else {
                    return false;
                };
                self.zoomed == Some(files)
                    || !self.groups.iter().any(|g| {
                        g.tree.contains(files)
                            && g.tree.contains(tool)
                            && !g.tree.members(files).contains(&tool)
                    })
            }
            _ => false,
        }
    }

    /// Open a file in an Editor and go there. With `files`, this pane stays in
    /// front and the keyboard stays where it is.
    pub(super) fn receive_file(
        &mut self,
        item: Item,
        files: Option<Item>,
        file: OpenFile,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new = !self.docks.panes.contains_key(&item);
        if new {
            self.docks.display(item.clone());
            self.create_pane(item.clone(), w, cx);
        }
        let preview = file.how == Open::Preview;
        let view = &self.docks.panes[&item].view;
        if !view.read(cx).editor_composing(cx) {
            view.update(cx, |v, cx| v.receive_file(file, cx));
        }
        let Some(files) = files else {
            // Files in another window shows a preview here. What the user types
            // after returning to this window must not reach the document.
            if preview && !new && self.tool_visible(&item) {
                return cx.notify();
            }
            return self.open_tool(item, w, cx);
        };
        if !new && (self.tool_visible(&item) || self.covers(&item, &files)) {
            return cx.notify();
        }
        // A link resolves later, when the keyboard may be somewhere else.
        let elsewhere = w
            .focused(cx)
            .filter(|_| !self.docks.panes[&files].focus.contains_focused(w, cx));
        // A held arrow key goes on in Files.
        let held = self.swallow_held;
        if !new {
            self.open_tool(item, w, cx);
        }
        self.open_tool(files, w, cx);
        self.swallow_held = held;
        if let Some(focus) = elsewhere {
            w.focus(&focus, cx);
        }
    }

    /// Git shows the history of the file that was opened last.
    pub(in crate::tabs) fn file_opened(&self, path: &std::path::Path, cx: &mut Context<Self>) {
        if let Some(git) = self
            .existing(Kind::Git)
            .and_then(|i| self.docks.panes.get(&i))
        {
            git.view
                .update(cx, |v, cx| v.git_file(Some(path.to_owned()), cx));
        }
    }

    pub(in crate::tabs) fn visible_views(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sync_board(cx);
        let tools: std::collections::HashSet<_> = self.items().cloned().collect();
        let lead = self.existing(Kind::Files);
        let files = lead.is_some();
        let before = std::mem::replace(&mut self.docks.lead, lead);
        if !files && let Some(pane) = before.and_then(|item| self.docks.panes.get(&item)) {
            self.docks.closed = Some(pane.closed(cx));
        }
        self.closed.shown(&tools);
        self.docks.recent.retain(|i| tools.contains(i));
        self.docks.panes.retain(|item, p| {
            let kept = tools.contains(item) || p.view.read(cx).busy();
            if !kept {
                crate::views::player::wish(None, cx);
            }
            kept
        });
        let mut missing: Vec<_> = tools
            .iter()
            .filter(|i| matches!(i, Item::Builtin(..)) && !self.docks.panes.contains_key(i))
            .cloned()
            .collect();
        missing.sort_by_key(Item::id);
        for item in missing {
            self.create_pane(item, w, cx);
        }
        if files {
            // Files leads from now on. A new pane has opened at the choice.
            self.docks.chosen = None;
        }
        let visible: Vec<_> = self
            .docks
            .slots
            .iter()
            .flat_map(Dock::visible)
            .chain(self.local_visible())
            .collect();
        for (item, pane) in &self.docks.panes {
            let shown = visible.contains(&item);
            pane.view.update(cx, |v, cx| v.set_visible(shown, cx));
        }
        for (id, view) in &self.docks.hosts {
            let shown = visible
                .iter()
                .any(|v| matches!(v, Item::Host(i, _) if i == id));
            view.update(cx, |v, cx| v.set_visible(shown, cx));
        }
        self.sync_folder_sources(cx);
    }
}
