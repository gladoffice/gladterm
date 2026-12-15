//! One keyboard target, independent visible PTYs, and window-wide docks.
mod board;
mod docks;
pub(super) mod layout;
mod preferences;
mod surface;
mod titles;
mod toolbar;
use super::chat::Harness;
use docks::{Docks, Side};
use layout::{Axis, Group};
use std::path::PathBuf;
use surface::{Drag, Geometry};
mod find;
mod panel;
mod picker;
mod remote;
mod workspace;
use super::{Access, Client, Grid, Mode, Reader, grid, plugins, wire};
use gpui::{App, Context, Entity, EventEmitter, KeyDownEvent, ScrollHandle, Window, prelude::*};
use panel::Panel;
pub(super) use remote::Route;

#[derive(Clone, Copy)]
pub enum Action {
    Board,
    Visit(u64),
    NewIn(u64),
    Layout,
    Cycle,
    ZoomPane,
    Toggle(Side),
    Split(Axis),
    Open,
    Chat(Harness),
    Access,
    Plugins,
    Find,
    SearchTabs,
    Preferences,
    RenameTab(usize),
    Reconnect,
    Sessions,
    Hosts,
    Select(u64),
    Detach,
}

impl EventEmitter<Action> for Client {}

#[derive(Clone)]
enum Placement {
    Sibling(u64),
    Tab,
    Chat(String),
    Split(Axis),
    Yazi(Side),
}

#[derive(Default)]
pub struct Settings {
    pub plugins: plugins::Selection,
    pub observe: bool,
    pub feed: Option<super::feed::Source>,
    pub rich: bool,
    pub metrics: grid::Metrics,
}

pub struct Tabs {
    logo: std::sync::Arc<gpui::Image>,
    launchers: Option<PathBuf>,
    primary: Route,
    // Layout keys belong to this window. PTY numbers belong to a daemon.
    next_key: u64,
    pages: Vec<(u64, Entity<Client>)>,
    current: usize,
    groups: Vec<Group>,
    group: usize,
    docks: Docks,
    board: Option<board::Board>,
    geometry: Geometry,
    // Temporary view of one leaf. Never mutate the saved split tree to zoom.
    zoomed: Option<u64>,
    drag: Option<Drag>,
    scroll: ScrollHandle,
    app_menu: Option<toolbar::AppMenu>,
    panel: Option<Panel>,
    panel_focus: gpui::FocusHandle,
}

impl Tabs {
    pub fn new(
        path: String,
        project: PathBuf,
        first: Option<wire::Session>,
        options: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut tabs = Self {
            logo: std::sync::Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Svg,
                include_bytes!("../../assets/gladterm.svg").to_vec(),
            )),
            launchers: std::env::var_os("GLADTERM_LAUNCHERS").map(PathBuf::from),
            primary: Route::Primary(path),
            next_key: 0,
            pages: vec![],
            current: 0,
            groups: vec![],
            group: 0,
            docks: Docks::new(project),
            board: None,
            geometry: Geometry::default(),
            zoomed: None,
            drag: None,
            scroll: ScrollHandle::new(),
            app_menu: None,
            panel: None,
            panel_focus: cx.focus_handle(),
        };
        let mut fullscreen = crate::platform::window::FullscreenRestore::default();
        cx.observe_window_bounds(window, move |tabs: &mut Self, w, cx| {
            if !fullscreen.pending(w, cx) && tabs.panel.is_none() {
                tabs.reflow(w, cx);
            }
        })
        .detach();
        cx.observe_window_activation(window, |tabs, w, cx| {
            if !w.is_window_active() {
                tabs.dismiss_menu(w, cx);
            }
        })
        .detach();
        let owner = cx.weak_entity();
        window.on_window_should_close(cx, move |w, cx| {
            owner
                .update(cx, |tabs, cx| tabs.should_close(w, cx))
                .unwrap_or(true)
        });
        match first {
            Some(session) => tabs.add(
                tabs.primary.clone(),
                session,
                options,
                Placement::Tab,
                window,
                cx,
            ),
            None => tabs.browse(window, cx),
        }
        tabs
    }

    fn add(
        &mut self,
        route: Route,
        session: wire::Session,
        settings: Settings,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.next_key += 1;
        let id = self.next_key;
        match placement {
            Placement::Tab | Placement::Sibling(_) | Placement::Chat(_) => {
                self.groups.push(Group::new(id))
            }
            Placement::Split(axis) => {
                let group = &mut self.groups[self.group];
                group.tree.split(group.selected, id, axis);
            }
            Placement::Yazi(side) => self.docks.add_yazi(id, side),
        }
        self.push(id, route, session, settings, window, cx);
        self.current = self.pages.len() - 1;
        self.finish_pending(None, window, cx);
    }

    // Create inactive tabs first. Restoring a window must never briefly
    // resize every hidden PTY or send a focus report to each program.
    fn push(
        &mut self,
        id: u64,
        route: Route,
        session: wire::Session,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tabs = cx.weak_entity();
        let client = cx.new(|cx| Client::new(tabs, route, session, settings, window, cx));
        cx.subscribe_in(&client, window, Self::action).detach();
        // The global toolbar depends on mode changes, not on terminal frames.
        let mut state = client.read(cx).toolbar_state(cx);
        cx.observe(&client, move |tabs, child, cx| {
            let next = child.read(cx).toolbar_state(cx);
            if state != next {
                state = next;
                if tabs.pages.get(tabs.current).is_some_and(|p| p.0 == id) {
                    cx.notify()
                }
            }
        })
        .detach();
        self.pages.push((id, client));
    }

    fn title(&self, window: &mut Window, cx: &App) {
        let (id, page) = &self.pages[self.current];
        let mode = if page.read(cx).view.watching() {
            "Watching"
        } else {
            "Session"
        };
        let page = page.read(cx);
        let mut title = format!("GladTerm · {mode} {}", page.view.id);
        if let Some(host) = page.route.host() {
            title.push_str(" · ");
            title.push_str(&host.target);
        }
        if self.docks.yazi != Some(*id)
            && let Some(name) = &self.groups[self.group].name
        {
            title.push_str(" · ");
            title.push_str(name);
        }
        window.set_window_title(&title);
    }

    fn action(
        &mut self,
        source: &Entity<Client>,
        action: &Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panel.is_some()
            || self.pages[self.current].1 != *source
            || matches!(action, Action::Select(id) if *id == self.pages[self.current].0)
        {
            return;
        }
        // A replacement service may now own the same socket path.
        if matches!(
            action,
            Action::Open
                | Action::NewIn(_)
                | Action::Visit(_)
                | Action::Split(_)
                | Action::Chat(_)
                | Action::Sessions
                | Action::Access
                | Action::Plugins
                | Action::Find
        ) && matches!(source.read(cx).mode, Mode::Disconnected)
        {
            return source.update(cx, |page, cx| {
                page.status(
                    "Disconnected. Restore the connection and press F5 to reconnect.",
                    cx,
                );
            });
        }
        match *action {
            Action::Board => self.toggle_board(window, cx),
            Action::Visit(id) => self.visit(id, window, cx),
            Action::NewIn(id) => self.connect(None, Placement::Sibling(id), window, cx),
            Action::Layout => self.layout_menu(window, cx),
            Action::Toggle(side) => self.toggle(side, window, cx),
            Action::Cycle => self.cycle(window, cx),
            Action::ZoomPane => {
                self.zoomed = self.zoomed.is_none().then_some(self.pages[self.current].0);
                self.reflow(window, cx);
            }
            Action::Split(axis) => self.start_split(axis, window, cx),
            Action::Find => self.find(window, cx),
            Action::Preferences => self.preferences(window, cx),
            Action::SearchTabs => self.open_titles(None, window, cx),
            Action::RenameTab(i) => self.open_titles(Some(i), window, cx),
            Action::Reconnect => self.reconnect(window, cx),
            Action::Access => self.change_access(window, cx),
            Action::Chat(h) => self.connect(None, Placement::Chat(h.program().into()), window, cx),
            Action::Open => self.open(None, window, cx),
            Action::Sessions => self.browse(window, cx),
            Action::Hosts => self.open_hosts(window, cx),
            Action::Plugins => self.pick_plugins(window, cx),
            Action::Select(id) => self.select(self.index(id), window, cx),
            Action::Detach if source.read(cx).reader.has_draft(cx) => {
                self.present(Panel::Detach, window, cx);
            }
            Action::Detach => self.detach(window, cx),
        }
    }

    fn detach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.pages[self.current].0;
        self.pages[self.current]
            .1
            .update(cx, |p, cx| p.hide(window, cx));
        self.pages.remove(self.current);
        if self.pages.is_empty() {
            return window.remove_window();
        }
        if self.docks.yazi == Some(id) {
            self.docks.remove_yazi();
        } else {
            let mut ids = self.pages.iter().map(|p| p.0).collect();
            let old = self.groups.remove(self.group);
            if let Some(g) = old.retain(&mut ids) {
                self.groups.insert(self.group, g);
            }
            if self.groups.is_empty() {
                // Detaching the last normal pane promotes the live Yazi pane.
                self.docks.remove_yazi();
                self.groups.push(Group::new(self.pages[0].0));
            }
            self.group = self.group.min(self.groups.len() - 1);
        }
        self.current = self.index(self.groups[self.group].selected);
        self.show(window, cx);
    }

    fn open(&mut self, resume: Option<(u64, Access)>, window: &mut Window, cx: &mut Context<Self>) {
        self.connect(resume, Placement::Tab, window, cx);
    }

    fn connect(
        &mut self,
        resume: Option<(u64, Access)>,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The picker can point at a different machine from the active tab.
        // Never inherit a directory or a launcher across that boundary.
        let source = if matches!(placement, Placement::Split(_)) {
            self.index(self.groups[self.group].selected)
        } else {
            self.current
        };
        let page = self.pages.get(source).map(|(_, p)| p.read(cx));
        let (route, instance, attach) = match self.panel.take() {
            Some(Panel::Sessions { route, list, .. }) => (route, list.instance.clone(), Some(list)),
            _ => {
                let page = page.unwrap();
                (page.route.clone(), page.view.instance.clone(), None)
            }
        };
        let parent = match placement {
            Placement::Sibling(id) => Some(id),
            _ => page.filter(|p| p.route == route).map(|p| p.view.id),
        };
        let launchers = self.launchers.clone().filter(|_| route.host().is_none());
        let path = route.path().to_owned();
        self.present(Panel::Busy, window, cx);
        let metrics = grid::Metrics::configured(cx, None);
        let dims = metrics.dimensions(window.viewport_size());
        let launch = placement.clone();
        let job = cx.background_spawn(async move {
            match (attach, resume) {
                (Some(list), Some((id, access))) => list.attach(&path, id, access).await,
                (None, Some((id, access))) => {
                    wire::Session::connect(&path, id, access, Some(&instance)).await
                }
                (_, None) => {
                    let helper;
                    let (argv, events): (&[&str], _) = match &launch {
                        Placement::Chat(plugin) => {
                            let builtin = Harness::lookup(plugin);
                            let name = builtin.map_or("adapter", Harness::program);
                            helper = launchers
                                .ok_or_else(|| {
                                    std::io::Error::other("Open a local tab to launch Chat.")
                                })?
                                .join(format!("gladterm-{name}"));
                            if !helper.is_file() {
                                return Err(std::io::Error::other(format!(
                                    "Reinstall GladTerm to restore {}.",
                                    helper.display()
                                )));
                            }
                            let exe = helper.to_str().ok_or_else(|| {
                                std::io::Error::other("Use a UTF-8 install directory.")
                            })?;
                            if let Some(h) = builtin {
                                (&[exe, "."], Some(h.program()))
                            } else {
                                let file = std::path::Path::new(plugin)
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .ok_or_else(|| {
                                        std::io::Error::other("Choose an installed Chat adapter.")
                                    })?;
                                (&[exe, ".", plugin.as_str()], Some(file))
                            }
                        }
                        Placement::Yazi(_) => (&["yazi"], None),
                        _ => (&[], None),
                    };
                    wire::Session::spawn(&path, dims, Some(&instance), parent, argv, events).await
                }
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(session) => this.add(
                    route,
                    session,
                    Settings {
                        metrics,
                        ..Settings::default()
                    },
                    placement,
                    window,
                    cx,
                ),
                Err(e) => {
                    let panel = if matches!(placement, Placement::Yazi(_)) {
                        Panel::ViewError(format!("Cannot start Yazi. Install yazi on the session host and check its PATH. {e}"))
                    } else if let Some(host) = route.host() {
                        Panel::Hosts(remote::Hosts::failed(host, e, cx))
                    } else {
                        Panel::Error(e.to_string())
                    };
                    this.finish_pending(Some(panel), window, cx);
                }
            });
        })
        .detach();
    }

    // A disconnected tab retains only its local state. Re-open both sockets
    // against the original service and never replay pending input.
    fn reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.pages[self.current].1.read(cx);
        let id = client.view.id;
        let access = client.view.access;
        let route = client.route.clone();
        let instance = client.view.instance.clone();
        self.present(Panel::Busy, window, cx);
        let join = cx.background_spawn(async move {
            route.ensure().await?;
            wire::Session::connect(route.path(), id, access, Some(&instance)).await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = join.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                tabs.pages[tabs.current]
                    .1
                    .update(cx, |client, cx| match result {
                        Ok(session) => {
                            let (view, frame, updates) = session.start(cx.background_executor());
                            client.view = view;
                            client.viewport = None;
                            client.frame = frame.into();
                            Client::listen(updates, w, cx);
                            if client.view.watching() {
                                client.terminal(w, cx);
                            } else {
                                client.pause("Reconnected. No keystrokes replayed.", w, cx);
                            }
                        }
                        Err(e) => {
                            client.status(format!("Reconnect failed. {e}   ·   F5 retries"), cx)
                        }
                    });
                tabs.finish_pending(None, w, cx);
            });
        })
        .detach();
    }

    // The page is hidden before this operation. Input stays suspended until
    // the service processes the access change after all preceding commands.
    fn change_access(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = &self.pages[self.current].1.read(cx).view;
        let next = if view.watching() {
            Access::Control
        } else {
            Access::Watch
        };
        let reply = match view.change_access(next) {
            Ok(reply) => reply,
            Err(e) => return self.present(Panel::Error(e), window, cx),
        };
        self.present(Panel::Busy, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = reply
                .recv()
                .await
                .unwrap_or_else(|_| Err("Connection lost. Check the session list.".into()));
            let _ = this.update_in(cx, |tabs, window, cx| {
                if let Err(e) = result {
                    return tabs.present(Panel::Error(e), window, cx);
                }
                tabs.pages[tabs.current].1.update(cx, |page, cx| {
                    page.view.access = next;
                    // Another controller may have resized behind the picker
                    // while frame polling was suspended.
                    page.viewport = None;
                    page.status(page.terminal_help(), cx);
                });
                tabs.finish_pending(None, window, cx);
            });
        })
        .detach();
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pages.is_empty() {
            return window.remove_window();
        }
        self.panel = None;
        self.select(self.current, window, cx);
    }
}

impl Client {
    fn new(
        tabs: gpui::WeakEntity<Tabs>,
        route: Route,
        mut session: wire::Session,
        mut settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut chat = None;
        if route.host().is_none()
            && settings.plugins.plugin == "auto"
            && let Some((path, plugin)) = session.events.take()
        {
            settings.plugins.plugin = "events".into();
            chat = crate::chat::Chat::new(&plugin).map(Box::new);
            if crate::worker::profile::acp_name(&plugin).is_some() {
                settings.rich = true;
            }
            settings.feed = Some(super::feed::Source {
                path,
                installed_adapter: plugin.ends_with(".adapter.lua"),
                draft: chat.is_some(),
                plugin,
            });
        }
        let (view, frame, updates) = session.start(cx.background_executor());
        let focus = cx.focus_handle();
        let mut client = Client {
            tabs,
            route,
            active: false,
            area: None,
            focus,
            ime: crate::platform::input::InputMethod::detect(cx),
            notice: String::new(),
            view,
            viewport: Some((frame.cols, frame.rows)),
            frame: frame.into(),
            plugins: Some(settings.plugins),
            observe: settings.observe,
            chat,
            menu: None,
            feed: settings.feed,
            mode: if settings.rich {
                Mode::Sleeping
            } else {
                Mode::Terminal
            },
            handoff: None,
            ime_check: None,
            grid: Grid::new(settings.metrics),
            reader: Reader::new(cx),
        };
        client.notice = client.terminal_help().into();

        cx.observe_window_activation(window, Client::activation)
            .detach();
        cx.observe_window_visibility(window, |this, visibility, window, cx| {
            this.view.set_pacing(
                this.area.is_some() && visibility.is_visible(),
                window.refresh_interval(cx),
            )
        })
        .detach();
        cx.observe_window_display(window, |this, window, cx| {
            this.view.set_pacing(
                this.area.is_some() && window.is_visible(),
                window.refresh_interval(cx),
            )
        })
        .detach();
        Self::listen(updates, window, cx);
        client
    }

    fn listen(
        updates: async_channel::Receiver<Result<wire::Frame, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(message) = updates.recv().await {
                if this
                    .update_in(cx, |client, window, cx| match message {
                        Ok(frame) => client.update(frame, window, cx),
                        Err(e) => client.pause(&e, window, cx),
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = this.update_in(cx, |client, window, cx| {
                client.switch(Mode::Disconnected, window, cx);
                client.status(
                    "Offline. Restore the connection, then press F5 to reconnect this tab.",
                    cx,
                );
            });
        })
        .detach();
    }

    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur(cx);
        self.area = None;
        self.view.set_pacing(false, None);
        if matches!(self.mode, Mode::Reader(_)) {
            self.switch(Mode::Sleeping, window, cx);
        }
    }

    pub fn shortcut(&self, key: &KeyDownEvent, cx: &App) -> Option<Action> {
        let stroke = &key.keystroke;
        let m = stroke.modifiers;
        if !(m.control ^ m.platform) || !m.secondary(cx) {
            return None;
        }
        let state = self.tabs.upgrade()?;
        let tabs = state.read(cx);
        let count = tabs.groups.len();
        if m.alt {
            // Shift + digit is a layout-dependent symbol on Linux.
            if !m.shift
                && let [digit @ b'1'..=b'9'] = stroke.key.as_bytes()
            {
                let index = usize::from(*digit - b'1');
                return (index < count).then(|| tabs.group_action(index));
            }
            return None;
        }
        match (m.shift, stroke.key.as_str()) {
            (true, "m") => Some(Action::Board),
            (true, "l") => Some(Action::Layout),
            (true, "b") => Some(Action::Toggle(Side::Left)),
            (true, "k") => Some(Action::Toggle(Side::Right)),
            (true, "j") => Some(Action::Toggle(Side::Bottom)),
            (true, "right") => Some(Action::Split(Axis::Across)),
            (true, "down") => Some(Action::Split(Axis::Down)),
            (true, "space") => Some(Action::Cycle),
            (true, "z") if tabs.can_zoom() => Some(Action::ZoomPane),
            (true, "f") if matches!(self.mode, Mode::Terminal) => Some(Action::Find),
            (true, "g") => Some(Action::SearchTabs),
            (true, "r") => Some(Action::RenameTab(tabs.group)),
            (true, "o") => Some(Action::Sessions),
            (true, "p") => Some(Action::Plugins),
            (true, "a") if tabs.launchers.is_some() && self.route.host().is_none() => {
                Some(Action::Chat(Harness::Claude))
            }
            (true, "d") if tabs.launchers.is_some() && self.route.host().is_none() => {
                Some(Action::Chat(Harness::Codex))
            }
            (true, "w") => Some(Action::Detach),
            (false, "pageup") | (true, "tab") if count > 1 => {
                Some(tabs.group_action((tabs.group + count - 1) % count))
            }
            (false, "pagedown" | "tab") if count > 1 => {
                Some(tabs.group_action((tabs.group + 1) % count))
            }
            _ => Action::session_shortcut(stroke, cx),
        }
    }
}

impl Action {
    // These commands are also available before any session has been attached.
    fn session_shortcut(stroke: &gpui::Keystroke, cx: &App) -> Option<Self> {
        let command = gpui::Modifiers::secondary_key(cx);
        let shifted = command | gpui::Modifiers::shift();
        match stroke.key.as_str() {
            "," if stroke.modifiers == command => Some(Self::Preferences),
            "h" if stroke.modifiers == shifted => Some(Self::Hosts),
            "t" if stroke.modifiers == shifted => Some(Self::Open),
            _ => None,
        }
    }
}
