//! One keyboard target, independent visible PTYs, and window-wide docks.
mod docks;
pub(super) mod layout;
mod surface;
use super::chat::Harness;
use docks::{Docks, Side};
use layout::{Axis, Group};
use std::path::PathBuf;
use surface::{Drag, Geometry};
mod find;
mod panel;
mod picker;
mod workspace;
use super::{Access, Client, Grid, Handoff, Mode, Reader, grid, plugins, wire};
use gpui::{
    App, Context, Div, Entity, EventEmitter, FontWeight, KeyDownEvent, MouseButton, ScrollHandle,
    Window, div, prelude::*, px, rgb,
};
use panel::Panel;

#[derive(Clone, Copy)]
pub enum Action {
    Layout,
    Cycle,
    Toggle(Side),
    Split(Axis),
    Open,
    Chat(Harness),
    Access,
    Plugins,
    Find,
    Reconnect,
    Sessions,
    Select(u64),
    Detach,
}

impl EventEmitter<Action> for Client {}

#[derive(Clone, Copy)]
enum Placement {
    Tab,
    Chat(Harness),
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
    pub(super) logo: std::sync::Arc<gpui::Image>,
    launchers: Option<PathBuf>,
    path: String,
    instance: Option<String>,
    pages: Vec<(u64, Entity<Client>)>,
    current: usize,
    groups: Vec<Group>,
    group: usize,
    docks: Docks,
    geometry: Geometry,
    drag: Option<Drag>,
    scroll: ScrollHandle,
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
            path,
            instance: None,
            pages: vec![],
            current: 0,
            groups: vec![],
            group: 0,
            docks: Docks::new(project),
            geometry: Geometry::default(),
            drag: None,
            scroll: ScrollHandle::new(),
            panel: None,
            panel_focus: cx.focus_handle(),
        };
        cx.observe_window_bounds(window, |tabs: &mut Self, w, cx| {
            if tabs.panel.is_none() {
                tabs.reflow(w, cx);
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
            Some(session) => tabs.add(session, options, Placement::Tab, window, cx),
            None => tabs.browse(window, cx),
        }
        tabs
    }

    fn add(
        &mut self,
        session: wire::Session,
        settings: Settings,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = session.id;
        self.instance = Some(session.instance.clone());
        match placement {
            Placement::Tab | Placement::Chat(_) => self.groups.push(Group::new(id)),
            Placement::Split(axis) => {
                let group = &mut self.groups[self.group];
                group.tree.split(group.selected, id, axis);
            }
            Placement::Yazi(side) => self.docks.add_yazi(id, side),
        }
        self.push(session, settings, window, cx);
        self.current = self.pages.len() - 1;
        self.finish_pending(None, window, cx);
    }

    // Create inactive tabs first. Restoring a window must never briefly
    // resize every hidden PTY or send a focus report to each program.
    fn push(
        &mut self,
        session: wire::Session,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = session.id;
        let tabs = cx.weak_entity();
        let client = cx.new(|cx| Client::new(tabs, session, settings, window, cx));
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
        window.set_window_title(&format!("GladTerm · {mode} {id}"));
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
            Action::Layout => self.layout_menu(window, cx),
            Action::Toggle(side) => self.toggle(side, window, cx),
            Action::Cycle => self.cycle(window, cx),
            Action::Split(axis) => self.start_split(axis, window, cx),
            Action::Find => self.find(window, cx),
            Action::Reconnect => self.reconnect(window, cx),
            Action::Access => self.change_access(window, cx),
            Action::Chat(h) => self.connect(None, Placement::Chat(h), window, cx),
            Action::Open => self.open(None, window, cx),
            Action::Sessions => self.browse(window, cx),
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

    fn open(
        &mut self,
        resume: Option<(wire::SessionList, u64, Access)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.connect(resume, Placement::Tab, window, cx);
    }

    fn connect(
        &mut self,
        resume: Option<(wire::SessionList, u64, Access)>,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.present(Panel::Busy, window, cx);
        let metrics = grid::Metrics::configured(cx, None);
        let dims = metrics.dimensions(window.viewport_size());
        let path = self.path.clone();
        let instance = self.instance.clone();
        let parent = self.groups.get(self.group).map(|g| g.selected);
        let launchers = self.launchers.clone();
        let job = cx.background_spawn(async move {
            match resume {
                Some((list, id, access)) => list.attach(&path, id, access).await,
                None => {
                    let helper;
                    let (argv, events): (&[&str], _) = match placement {
                        Placement::Chat(h) => {
                            helper = launchers.unwrap().join(format!("gladterm-{}", h.program()));
                            if !helper.is_file() {
                                return Err(std::io::Error::other(format!(
                                    "Reinstall GladTerm to restore {}.",
                                    helper.display()
                                )));
                            }
                            let exe = helper.to_str().ok_or_else(|| {
                                std::io::Error::other("Use a UTF-8 install directory.")
                            })?;
                            (&[exe, "."], Some(h.program()))
                        }
                        Placement::Yazi(_) => (&["yazi"], None),
                        _ => (&[], None),
                    };
                    wire::Session::spawn(&path, dims, instance.as_deref(), parent, argv, events)
                        .await
                }
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(session) => this.add(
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
        let (id, client) = &self.pages[self.current];
        let id = *id;
        let access = client.read(cx).view.access;
        let path = self.path.clone();
        let instance = self.instance.clone().unwrap();
        self.present(Panel::Busy, window, cx);
        let join = cx.background_spawn(async move {
            wire::Session::connect(&path, id, access, Some(&instance)).await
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
        mut session: wire::Session,
        mut settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut chat = None;
        if settings.plugins.plugin == "auto"
            && let Some((path, plugin)) = session.events.take()
        {
            settings.plugins.plugin = "events".into();
            chat = crate::chat::Chat::new(&plugin).map(Box::new);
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
            active: false,
            area: None,
            focus,
            xim: cx.compositor_name() == "X11"
                && std::env::var("XMODIFIERS").is_ok_and(|value| {
                    value
                        .strip_prefix("@im=")
                        .is_some_and(|im| !im.is_empty() && im != "none")
                }),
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
        if !m.control || m.platform {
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
            (true, "l") => Some(Action::Layout),
            (true, "b") => Some(Action::Toggle(Side::Left)),
            (true, "k") => Some(Action::Toggle(Side::Right)),
            (true, "j") => Some(Action::Toggle(Side::Bottom)),
            (true, "right") => Some(Action::Split(Axis::Across)),
            (true, "down") => Some(Action::Split(Axis::Down)),
            (true, "space") => Some(Action::Cycle),
            (true, "f") if matches!(self.mode, Mode::Terminal) => Some(Action::Find),
            (true, "o") => Some(Action::Sessions),
            (true, "p") => Some(Action::Plugins),
            (true, "a") if tabs.launchers.is_some() => Some(Action::Chat(Harness::Claude)),
            (true, "d") if tabs.launchers.is_some() => Some(Action::Chat(Harness::Codex)),
            (true, "t") => Some(Action::Open),
            (true, "w") => Some(Action::Detach),
            (false, "pageup") | (true, "tab") if count > 1 => {
                Some(tabs.group_action((tabs.group + count - 1) % count))
            }
            (false, "pagedown" | "tab") if count > 1 => {
                Some(tabs.group_action((tabs.group + 1) % count))
            }
            _ => None,
        }
    }

    pub fn tab_strip(&self, tabs: &Tabs, cx: &mut Context<Self>) -> Div {
        let mut row = div()
            .id("tabs")
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .overflow_x_scroll()
            .track_scroll(&tabs.scroll)
            .gap(px(4.));
        let current = tabs.group;
        let button =
            |id: gpui::ElementId, action| {
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(30.))
                    .rounded_md()
                    .cursor_pointer()
                    .text_size(px(14.))
                    .text_color(rgb(0xa6b8cf))
                    .hover(|s| s.bg(rgb(0x293d54)).text_color(rgb(0xe4efff)))
                    .on_mouse_down(MouseButton::Left, |_, win, _| win.prevent_default())
                    .id(id)
                    .on_click(cx.listener(move |client, _, w, cx| {
                        client.request(Handoff::Tab(action), w, cx)
                    }))
            };
        for (index, group) in tabs.groups.iter().enumerate() {
            let id = group.selected;
            row = row.child(
                button(("session", index).into(), tabs.group_action(index))
                    .px_3()
                    .when(index == current, |s| {
                        s.bg(rgb(0x293d54))
                            .text_color(rgb(crate::SKY))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(if matches!(group.tree, layout::Tile::Pane(_)) {
                        format!("PTY  {id}")
                    } else {
                        format!("▥  PTY  {id}")
                    }),
            );
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_1()
            .child(row)
            .when(
                tabs.launchers.is_some() && self.area.is_some_and(|r| r.w >= 900.),
                |bar| {
                    bar.child(
                        button("claude".into(), Action::Chat(Harness::Claude))
                            .px_2()
                            .child("+ Claude"),
                    )
                    .child(
                        button("codex".into(), Action::Chat(Harness::Codex))
                            .px_2()
                            .child("+ Codex"),
                    )
                },
            )
            .child(
                button("layout".into(), Action::Layout)
                    .px_2()
                    .child("Layout"),
            )
            .child(
                button("new-tab".into(), Action::Open)
                    .w(px(32.))
                    .child("＋"),
            )
            .child(
                button("detach".into(), Action::Detach)
                    .w(px(32.))
                    .child("×"),
            )
    }
}
