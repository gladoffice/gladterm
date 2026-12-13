//! Only the selected tab owns window focus, geometry and a live projection.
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
    Open,
    Access,
    Plugins,
    Find,
    Reconnect,
    Sessions,
    Select(usize),
    Detach,
}

impl EventEmitter<Action> for Client {}

#[derive(Default)]
pub struct Settings {
    pub plugins: plugins::Selection,
    pub observe: bool,
    pub feed: Option<super::feed::Source>,
    pub rich: bool,
    pub metrics: grid::Metrics,
}

pub struct Tabs {
    path: String,
    instance: Option<String>,
    pages: Vec<(u64, Entity<Client>)>,
    current: usize,
    scroll: ScrollHandle,
    panel: Option<Panel>,
    panel_focus: gpui::FocusHandle,
}

impl Tabs {
    pub fn new(
        path: String,
        first: Option<wire::Session>,
        options: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut tabs = Self {
            path,
            instance: None,
            pages: vec![],
            current: 0,
            scroll: ScrollHandle::new(),
            panel: None,
            panel_focus: cx.focus_handle(),
        };
        let owner = cx.weak_entity();
        window.on_window_should_close(cx, move |w, cx| {
            owner
                .update(cx, |tabs, cx| tabs.should_close(w, cx))
                .unwrap_or(true)
        });
        match first {
            Some(session) => tabs.add(session, options, window, cx),
            None => tabs.browse(window, cx),
        }
        tabs
    }

    fn add(
        &mut self,
        session: wire::Session,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.instance = Some(session.instance.clone());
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
            || matches!(action, Action::Select(index) if *index == self.current)
        {
            return;
        }
        // A replacement service may now own the same socket path.
        if matches!(
            action,
            Action::Open | Action::Sessions | Action::Access | Action::Plugins | Action::Find
        ) && matches!(source.read(cx).mode, Mode::Disconnected)
        {
            return source.update(cx, |page, cx| {
                page.status(
                    "Disconnected. Restore the connection and press F5 to reconnect.",
                    cx,
                );
            });
        }
        source.update(cx, |page, cx| page.hide(window, cx));
        match *action {
            Action::Find => return self.find(window, cx),
            Action::Reconnect => return self.reconnect(window, cx),
            Action::Access => return self.change_access(window, cx),
            Action::Open => return self.open(None, window, cx),
            Action::Sessions => return self.browse(window, cx),
            Action::Plugins => return self.pick_plugins(window, cx),
            Action::Select(index) => self.current = index,
            Action::Detach if source.read(cx).reader.has_draft(cx) => {
                return self.present(Panel::Detach, window, cx);
            }
            Action::Detach => return self.detach(window, cx),
        }
        self.show(window, cx);
    }

    fn detach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pages.remove(self.current);
        if self.pages.is_empty() {
            window.remove_window();
            return;
        }
        self.current = self.current.min(self.pages.len() - 1);
        self.show(window, cx);
    }

    fn open(
        &mut self,
        resume: Option<(wire::SessionList, u64, Access)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.present(Panel::Busy, window, cx);
        let metrics = grid::Metrics::configured(cx, None);
        let dims = metrics.dimensions(window.viewport_size());
        let path = self.path.clone();
        let instance = self.instance.clone();
        let parent = self.pages.get(self.current).map(|(id, _)| *id);
        let job = cx.background_spawn(async move {
            match resume {
                Some((list, id, access)) => list.attach(&path, id, access).await,
                None => wire::Session::shell(&path, dims, instance.as_deref(), parent).await,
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
                    window,
                    cx,
                ),
                Err(e) => this.present(Panel::Error(e.to_string()), window, cx),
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
        self.title(window, cx);
        let (_, page) = &self.pages[self.current];
        self.scroll.scroll_to_item(self.current);
        page.update(cx, |page, cx| {
            page.active = true;
            page.view
                .set_pacing(window.is_visible(), window.refresh_interval(cx));
            if matches!(page.mode, Mode::Sleeping) {
                page.enable(window, cx);
            } else {
                window.focus(&page.focus, cx);
                page.resize(window, cx);
                page.activation(window, cx);
            }
        });
        cx.notify();
    }
}

impl Render for Tabs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().size_full().bg(rgb(0x10151e));
        if let Some(panel) = &self.panel {
            root.child(self.render_panel(panel, cx))
        } else {
            root.child(self.pages[self.current].1.clone())
        }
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
        if settings.plugins.plugin == "auto"
            && let Some((path, plugin)) = session.events.take()
        {
            settings.plugins.plugin = "events".into();
            settings.feed = Some(super::feed::Source {
                path,
                installed_adapter: plugin != "builtin",
                plugin,
                draft: false,
            });
        }
        let (view, frame, updates) = session.start(cx.background_executor());
        let focus = cx.focus_handle();
        let mut client = Client {
            tabs,
            active: false,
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
        cx.observe_window_bounds(window, Client::resize).detach();
        cx.observe_window_activation(window, Client::activation)
            .detach();
        cx.observe_window_visibility(window, |this, visibility, window, cx| {
            this.view.set_pacing(
                this.active && visibility.is_visible(),
                window.refresh_interval(cx),
            )
        })
        .detach();
        cx.observe_window_display(window, |this, window, cx| {
            this.view.set_pacing(
                this.active && window.is_visible(),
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
        if self.frame.mode("focus") {
            self.raw(b"\x1b[O".to_vec(), window, cx);
        }
        self.active = false;
        self.view.set_pacing(false, None);
        self.ime_check = None;
        self.handoff = None;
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
        let count = tabs.pages.len();
        if m.alt {
            // Shift + digit is a layout-dependent symbol on Linux.
            if !m.shift
                && let [digit @ b'1'..=b'9'] = stroke.key.as_bytes()
            {
                let index = usize::from(*digit - b'1');
                return (index < count).then_some(Action::Select(index));
            }
            return None;
        }
        match (m.shift, stroke.key.as_str()) {
            (true, "f") if matches!(self.mode, Mode::Terminal) => Some(Action::Find),
            (true, "o") => Some(Action::Sessions),
            (true, "p") => Some(Action::Plugins),
            (true, "t") => Some(Action::Open),
            (true, "w") => Some(Action::Detach),
            (false, "pageup") | (true, "tab") if count > 1 => {
                Some(Action::Select((tabs.current + count - 1) % count))
            }
            (false, "pagedown" | "tab") if count > 1 => {
                Some(Action::Select((tabs.current + 1) % count))
            }
            _ => None,
        }
    }

    pub fn tab_strip(&self, cx: &mut Context<Self>) -> Div {
        let owner = self.tabs.upgrade().unwrap();
        let tabs = owner.read(cx);
        let mut row = div()
            .id("tabs")
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .overflow_x_scroll()
            .track_scroll(&tabs.scroll)
            .gap(px(4.));
        let current = tabs.current;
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
        for (index, (id, _)) in tabs.pages.iter().enumerate() {
            row = row.child(
                button(("session", index).into(), Action::Select(index))
                    .px_3()
                    .when(index == current, |s| {
                        s.bg(rgb(0x293d54))
                            .text_color(rgb(0x84e6ce))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(format!("PTY  {id}")),
            );
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_1()
            .child(row)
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
