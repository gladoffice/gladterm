//! Only the selected tab owns window focus, geometry and a live projection.
use super::{Client, Grid, HELP, Handoff, Mode, Reader, View, grid, wire};
use gpui::{
    App, Context, Div, Entity, EventEmitter, FontWeight, KeyDownEvent, MouseButton, ScrollHandle,
    Window, div, prelude::*, px, rgb,
};

#[derive(Clone, Copy)]
pub enum Action {
    Open,
    Select(usize),
    Detach,
}

impl EventEmitter<Action> for Client {}

pub struct Settings {
    pub plugin: String,
    pub rules: Vec<String>,
    pub observe: bool,
    pub rich: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            plugin: "builtin".into(),
            rules: vec![],
            observe: false,
            rich: false,
        }
    }
}

pub struct Tabs {
    path: String,
    pages: Vec<(u64, Entity<Client>)>,
    current: usize,
    scroll: ScrollHandle,
    opening: bool,
}

impl Tabs {
    pub fn new(
        path: String,
        first: wire::Session,
        options: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut tabs = Self {
            path,
            pages: vec![],
            current: 0,
            scroll: ScrollHandle::new(),
            opening: false,
        };
        tabs.add(first, options, window, cx);
        tabs
    }

    fn add(
        &mut self,
        session: wire::Session,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = session.view.id;
        let tabs = cx.weak_entity();
        let client = cx.new(|cx| Client::new(tabs, session, settings, window, cx));
        cx.subscribe_in(&client, window, Self::action).detach();
        self.pages.push((id, client));
        self.current = self.pages.len() - 1;
        self.scroll.scroll_to_item(self.current);
        window.set_window_title(&format!("GladTerm · Session {id}"));
        cx.notify();
    }

    fn action(
        &mut self,
        source: &Entity<Client>,
        action: &Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.opening
            || self.pages[self.current].1 != *source
            || matches!(action, Action::Select(index) if *index == self.current)
        {
            return;
        }
        // A replacement service may now own the same socket path.
        if matches!(action, Action::Open) && matches!(source.read(cx).mode, Mode::Disconnected) {
            return source.update(cx, |page, cx| {
                page.status(
                    "Disconnected. Check ./gladterm list and open a new window.",
                    cx,
                );
            });
        }
        source.update(cx, |page, cx| page.hide(window, cx));
        match *action {
            Action::Open => {
                self.opening = true;
                cx.notify();
                let dims = grid::Metrics::default().dimensions(window.viewport_size());
                let path = self.path.clone();
                let job = cx.background_spawn(async move { View::shell(&path, dims) });
                cx.spawn_in(window, async move |this, cx| {
                    let result = job.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.opening = false;
                        match result {
                            Ok(session) => this.add(session, Settings::default(), window, cx),
                            Err(e) => {
                                this.show(window, cx);
                                this.pages[this.current].1.update(cx, |page, cx| {
                                    if matches!(page.mode, Mode::Disconnected) {
                                        return;
                                    }
                                    page.pause(
                                        &format!("Cannot open tab. Check ./gladterm list. {e}"),
                                        window,
                                        cx,
                                    )
                                });
                            }
                        }
                    });
                })
                .detach();
                return;
            }
            Action::Select(index) => self.current = index,
            Action::Detach => {
                self.pages.remove(self.current);
                if self.pages.is_empty() {
                    window.remove_window();
                    return;
                }
                self.current = self.current.min(self.pages.len() - 1);
            }
        }
        self.show(window, cx);
    }

    fn show(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (id, page) = &self.pages[self.current];
        window.set_window_title(&format!("GladTerm · Session {id}"));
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
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let root = div().size_full().bg(rgb(0x10151e));
        if self.opening {
            root.flex()
                .justify_center()
                .items_center()
                .text_color(rgb(0x95aac2))
                .child("Opening shell…")
        } else {
            root.child(self.pages[self.current].1.clone())
        }
    }
}

impl Client {
    fn new(
        tabs: gpui::WeakEntity<Tabs>,
        wire::Session {
            view,
            frame,
            updates,
        }: wire::Session,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut client = Client {
            tabs,
            active: true,
            focus,
            xim: cx.compositor_name() == "X11"
                && std::env::var("XMODIFIERS").is_ok_and(|value| {
                    value
                        .strip_prefix("@im=")
                        .is_some_and(|im| !im.is_empty() && im != "none")
                }),
            view,
            viewport: (frame.cols, frame.rows),
            frame: frame.into(),
            plugin: settings.plugin,
            rules: settings.rules,
            observe: settings.observe,
            mode: Mode::Terminal,
            handoff: None,
            ime_check: None,
            grid: Grid::default(),
            reader: Reader::new(cx),
            notice: HELP.to_owned(),
        };
        cx.observe_window_bounds(window, Client::resize).detach();
        cx.observe_window_activation(window, Client::activation)
            .detach();
        client
            .view
            .set_pacing(window.is_visible(), window.refresh_interval(cx));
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
                    "Last known screen. Check ./gladterm list and open a new window.",
                    cx,
                );
            });
        })
        .detach();
        if settings.rich {
            client.enable(window, cx);
        } else {
            client.resize(window, cx);
        }
        client
    }

    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.frame.mode("focus") {
            self.raw(b"\x1b[O".to_vec(), cx);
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
        if !m.control || m.alt || m.platform {
            return None;
        }
        let state = self.tabs.upgrade()?;
        let tabs = state.read(cx);
        let count = tabs.pages.len();
        match (m.shift, stroke.key.as_str()) {
            (true, "t") => Some(Action::Open),
            (true, "w") => Some(Action::Detach),
            (false, "pageup") if count > 1 => {
                Some(Action::Select((tabs.current + count - 1) % count))
            }
            (false, "pagedown") if count > 1 => Some(Action::Select((tabs.current + 1) % count)),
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
