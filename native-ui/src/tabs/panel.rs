//! The panel takes focus away from the entire PTY, including the text input handler.
use super::{Access, Route, Tabs, wire, workspace::Workspace};
use crate::i18n::{msg, tr};
use gpui::{
    Context, Div, FontWeight, KeyDownEvent, ScrollHandle, Window, div, prelude::*, px, rgb,
};

pub(super) enum Panel {
    Commands(Box<super::palette::Palette>),
    Layout(super::docks::Menu),
    Hosts(super::remote::Hosts),
    ViewError(String),
    Find(Box<super::find::Find>),
    Titles(super::titles::Titles),
    Preferences(Box<super::preferences::Editor>),
    Plugins(super::picker::Picker),
    Busy,
    Closing,
    Restoring {
        _job: gpui::Task<()>,
    },
    SaveFailed(String),
    Sessions {
        route: Route,
        list: wire::SessionList,
        workspace: Result<Option<Workspace>, String>,
        selected: usize,
        scroll: ScrollHandle,
    },
    DiscardWindow(usize),
    Detach,
    Error(String),
}

impl Tabs {
    pub(super) fn present(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.app_menu = None;
        if self.panel.is_none() {
            self.suspend(window, cx);
        }
        window.set_window_title(tr(match panel {
            Panel::Commands(ref p) => p.title(),
            Panel::Layout(_) => "GladTerm · Layout",
            Panel::Hosts(_) => "GladTerm · Hosts",
            Panel::ViewError(_) => "GladTerm · View",
            Panel::Find(_) => "GladTerm · Find",
            Panel::Preferences(_) => "GladTerm · Settings",
            Panel::Titles(ref t) if t.rename.is_some() => "GladTerm · Rename tab",
            Panel::Titles(_) => "GladTerm · Search tabs",
            Panel::Plugins(_) => "GladTerm · Plugins",
            Panel::Busy => "GladTerm · Connecting",
            Panel::Closing => "GladTerm · Closing",
            Panel::Restoring { .. } => "GladTerm · Restoring",
            Panel::SaveFailed(_) => "GladTerm · Save failed",
            Panel::Sessions { .. } => "GladTerm · Sessions",
            Panel::DiscardWindow(_) | Panel::Detach => "GladTerm · Unsaved drafts",
            Panel::Error(_) => "GladTerm · Connection failed",
        }));
        self.panel = Some(panel);
        window.focus(&self.panel_focus, cx);
        cx.notify();
    }

    pub(super) fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((_, active)) = self.pages.get(self.current) else {
            return true;
        };
        // A pending claim, release or new tab can change the layout we're
        // about to save. Keep input suspended until the service responds.
        if matches!(self.panel, Some(Panel::Busy | Panel::Closing)) {
            self.present(Panel::Closing, window, cx);
            return false;
        }
        if active.read(cx).composing(cx) {
            active.update(cx, |page, cx| page.status(crate::COMPOSING, cx));
            return false;
        }
        let count = self
            .pages
            .iter()
            .filter(|(_, c)| c.read(cx).reader.has_draft(cx))
            .count();
        if count == 0 {
            return self.save_before_close(window, cx);
        }
        if !matches!(self.panel, Some(Panel::DiscardWindow(_) | Panel::Detach)) {
            if self.panel.is_none() {
                active.update(cx, |page, cx| page.hide(window, cx));
            }
            self.present(Panel::DiscardWindow(count), window, cx);
        }
        false
    }

    pub(super) fn finish_pending(
        &mut self,
        panel: Option<Panel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.panel, Some(Panel::Closing)) {
            self.panel = None;
            if self.should_close(window, cx) {
                window.remove_window();
            }
        } else if let Some(panel) = panel {
            self.present(panel, window, cx);
        } else {
            self.show(window, cx);
        }
    }

    pub(super) fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let route = match &self.panel {
            Some(Panel::Sessions { route, .. }) => route.clone(),
            _ => self.pages.get(self.current).map_or_else(
                || self.primary.clone(),
                |(_, page)| page.read(cx).route.clone(),
            ),
        };
        self.browse_route(route, window, cx);
    }

    pub(super) fn browse_route(
        &mut self,
        route: Route,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.present(Panel::Busy, window, cx);
        let startup = self.pages.is_empty() && route == self.primary;
        let target = route.clone();
        let job = cx.background_spawn(async move {
            target.ensure().await?;
            wire::SessionList::load(target.path()).await.map(|list| {
                let workspace = if startup {
                    Workspace::load(&list).map_err(|e| e.to_string())
                } else {
                    Ok(None)
                };
                (list, workspace)
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, w, cx| {
                let panel = match result {
                    Ok((list, workspace)) => this.session_panel(route, list, workspace, cx),
                    Err(e) => match route.host() {
                        Some(h) => Panel::Hosts(super::remote::Hosts::failed(h, e, cx)),
                        None => Panel::Error(e.to_string()),
                    },
                };
                this.finish_pending(Some(panel), w, cx);
            });
        })
        .detach();
    }

    fn session_panel(
        &self,
        route: Route,
        list: wire::SessionList,
        workspace: Result<Option<Workspace>, String>,
        cx: &Context<Self>,
    ) -> Panel {
        if self.pages.iter().any(|(_, page)| {
            let page = page.read(cx);
            page.route == route && page.view.instance != list.instance
        }) {
            return Panel::Error(
                "Session service changed. Detach the old tabs or open a new window.".into(),
            );
        }
        let current = self.pages.get(self.current).map(|p| p.1.read(cx));
        let selected = if let Some(page) = current.filter(|p| p.route == route) {
            let Some(i) = list.entries.iter().position(|s| s.id == page.view.id) else {
                return Panel::Error("The current session is no longer connected.".into());
            };
            i
        } else {
            list.entries
                .iter()
                .position(|s| !s.controlled && s.exit.is_none())
                .unwrap_or(0)
        };
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(selected);
        Panel::Sessions {
            route,
            list,
            workspace,
            selected,
            scroll,
        }
    }

    fn session_index(&self, route: &Route, id: u64, cx: &Context<Self>) -> Option<usize> {
        self.pages.iter().position(|(_, page)| {
            let page = page.read(cx);
            &page.route == route && page.view.id == id
        })
    }

    fn choose(&mut self, index: usize, watch: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Sessions { route, list, .. }) = &self.panel else {
            return;
        };
        let entry = &list.entries[index];
        let id = entry.id;
        if let Some(i) = self.session_index(route, id, cx) {
            self.current = i;
            self.show(window, cx);
        } else {
            let access = if watch || entry.controlled {
                Access::Watch
            } else {
                Access::Control
            };
            self.open(Some((id, access)), window, cx);
        }
    }

    fn panel_key(&mut self, key: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.panel, Some(Panel::Commands(_))) {
            return self.palette_key(key, window, cx);
        }
        if matches!(self.panel, Some(Panel::Hosts(_))) {
            return self.host_key(key, window, cx);
        }
        if matches!(self.panel, Some(Panel::Find(_))) {
            return self.find_key(key, window, cx);
        }
        if matches!(self.panel, Some(Panel::Preferences(_))) {
            return self.preference_key(key, window, cx);
        }
        if matches!(self.panel, Some(Panel::Titles(_))) {
            return self.title_key(key, window, cx);
        }
        cx.stop_propagation();
        if !window.is_window_active() {
            return;
        }
        if matches!(self.panel, Some(Panel::Sessions { .. })) {
            use gladterm_control::Action as Cmd;
            match self.keys.lookup(&key.keystroke) {
                Some(Cmd::Settings) => return self.preferences(window, cx),
                Some(Cmd::Hosts) => return self.open_hosts(window, cx),
                Some(Cmd::NewTab) => return self.open(None, window, cx),
                _ => {}
            }
        }
        let modifiers = key.keystroke.modifiers;
        let key = key.keystroke.key.as_str();
        if modifiers != gpui::Modifiers::default() {
            return;
        }
        if matches!(self.panel, Some(Panel::Plugins(_))) && key != "escape" {
            return self.plugin_key(key, window, cx);
        }
        if key != "escape" && matches!(self.panel, Some(Panel::Layout(_))) {
            return self.menu_key(key, window, cx);
        }
        if key == "r" {
            return self.restore(window, cx);
        }
        if key == "escape" && matches!(self.panel, Some(Panel::Restoring { .. })) {
            return self.browse(window, cx);
        }
        if key == "f5" && matches!(self.panel, Some(Panel::Sessions { .. })) {
            return self.browse(window, cx);
        }
        if key == "escape" && !matches!(self.panel, Some(Panel::Busy | Panel::Closing)) {
            return self.show(window, cx);
        }
        if let Some(Panel::Sessions {
            list,
            selected,
            scroll,
            ..
        }) = &mut self.panel
            && !list.entries.is_empty()
        {
            let last = list.entries.len() - 1;
            *selected = match key {
                "up" => selected.saturating_sub(1),
                "down" => (*selected + 1).min(last),
                "home" => 0,
                "end" => last,
                "enter" | "w" => {
                    let i = *selected;
                    return self.choose(i, key == "w", window, cx);
                }
                _ => return,
            };
            scroll.scroll_to_item(*selected);
            cx.notify();
        }
    }

    fn session_rows(
        &self,
        route: &Route,
        list: &wire::SessionList,
        selected: usize,
        scroll: &ScrollHandle,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let mut rows = div()
            .id("session-list")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(scroll);
        for (i, entry) in list.entries.iter().enumerate() {
            let tab = self.session_index(route, entry.id, cx);
            let draft = tab.is_some_and(|t| self.pages[t].1.read(cx).reader.has_draft(cx));
            let action = match tab {
                Some(t) if t == self.current => "Current",
                Some(_) => "Switch",
                None if entry.controlled => "Watch",
                None if entry.exit.is_some() => "View",
                None => "Attach",
            };
            rows = rows.child(
                div()
                    .id(("pty", i))
                    .flex()
                    .items_center()
                    .h(px(48.))
                    .rounded_md()
                    .px_3()
                    .gap_3()
                    .when(i == selected, |s| s.bg(rgb(0x293d54)))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(0x314861)))
                    .on_click(cx.listener(move |this, _, w, cx| this.choose(i, false, w, cx)))
                    .child(
                        div()
                            .w(px(90.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("PTY  {}", entry.id)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_color(rgb(0x9eb3ce))
                            .child(match &entry.exit {
                                Some(_) => tr("Finished").to_owned(),
                                None => format!("PID  {}", entry.pid),
                            }),
                    )
                    .when(draft, |s| {
                        s.child(div().text_color(rgb(0xffd69a)).child(tr("Draft")))
                    })
                    .child(
                        div()
                            .text_color(rgb(if tab.is_none() && entry.controlled {
                                0xffd69a
                            } else {
                                crate::SKY
                            }))
                            .child(tr(action)),
                    ),
            );
        }
        rows
    }

    pub(super) fn render_panel(&self, panel: &Panel, cx: &mut Context<Self>) -> Div {
        let root = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .px_5()
            .py(px(crate::BAR))
            .track_focus(&self.panel_focus)
            .capture_key_down(cx.listener(Self::panel_key))
            .font_family(crate::UI_FONT)
            .text_size(px(15.))
            .line_height(px(22.))
            .text_color(rgb(0xd9e2ef));

        let card = div()
            .w_full()
            .max_w(px(560.))
            .max_h_full()
            .flex()
            .flex_col()
            .p_5()
            .gap_4()
            .border_1()
            .border_color(rgb(0x2a3c50))
            .bg(rgb(0x151f2c))
            .rounded_xl();
        let heading = |label: &'static str| {
            div()
                .flex_1()
                .text_size(px(21.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr(label))
        };
        let button = |label: &'static str| {
            div()
                .id(label)
                .cursor_pointer()
                .rounded_md()
                .py_1()
                .px_3()
                .bg(rgb(0x24364b))
                .hover(|s| s.bg(rgb(0x304962)))
                .child(tr(label))
        };
        let back = |label| button(label).on_click(cx.listener(|this, _, w, cx| this.show(w, cx)));
        let close = if self.pages.is_empty() {
            "Close"
        } else {
            "Back"
        };
        let actions = || div().flex().justify_end().items_center().gap_3();
        let content = match panel {
            Panel::Commands(p)=>self.render_palette(p,card,cx),
            Panel::Layout(menu)=>menu.render(card,cx),
            Panel::Hosts(hosts)=>hosts.render(card, self.launchers.is_some(), cx),
            Panel::ViewError(e)=>card.child(heading("View unavailable")).child(tr(e).to_owned()).child(actions().child(back(close))),
            Panel::Find(find) => find.render(card,self.pages[self.current].1.read(cx).view.watching(),cx),
            Panel::Preferences(editor) => editor.render(card, cx),
            Panel::Titles(t) => self.render_titles(t,card,cx),
            Panel::Plugins(picker) => picker.render(card, self.pages[self.current].1.read(cx).view.id, cx),
            Panel::Busy => return root.child(tr("Connecting…")),
            Panel::Closing => return root.child(tr("Finishing the session change before closing…")),
            Panel::Restoring { .. } => return root.child(tr("Restoring tabs…    Esc   Cancel")),
            Panel::SaveFailed(e) => card
                .child(heading("Could not save this window"))
                .child(tr(e).to_owned())
                .child(tr("Check your state directory permissions and available space."))
                .child(actions().child(back("Back")).child(
                    button("Close without saving").on_click(cx.listener(|_, _, w, _| w.remove_window())),
                )),
            Panel::Error(e) => card
                .child(heading("Could not connect"))
                .child(tr(e).to_owned())
                .child(tr("Check the socket and start ./gladterm serve if needed."))
                .child(actions().child(back(close)).child(
                    button("Retry list").on_click(cx.listener(|this, _, w, cx| this.browse(w, cx))),
                )),
            Panel::Detach | Panel::DiscardWindow(_) => {
                let (title, message, label) = match panel {
                    Panel::DiscardWindow(count) => (
                        "Close window?",
                        if *count == 1 {
                            tr("One tab has a local draft.").to_string()
                        } else {
                            msg("{} tabs have local drafts.", &[count])
                        },
                        "Discard and close",
                    ),
                    _ => (
                        "Detach tab?",
                        msg("PTY {} has a local draft.", &[&self.pages[self.current].1.read(cx).view.id]),
                        "Discard and detach",
                    ),
                };
                card.child(heading(title))
                    .child(message)
                    .child(tr("Draft text will be lost. Background sessions stay open."))
                    .child(
                        actions().child(back("Keep editing")).child(
                            div()
                                .id("discard")
                                .cursor_pointer()
                                .rounded_md()
                                .py_1()
                                .px_3()
                                .text_color(rgb(0xffb2b5))
                                .bg(rgb(0x432733))
                                .hover(|s| s.bg(rgb(0x61313a)))
                                .child(tr(label))
                                .on_click(cx.listener(|this, _, w, cx| {
                                    if matches!(this.panel, Some(Panel::Detach)) {
                                        this.detach(w, cx);
                                    } else if matches!(this.panel, Some(Panel::DiscardWindow(_)))
                                        && this.save_before_close(w, cx)
                                    {
                                        w.remove_window();
                                    }
                                })),
                        ),
                    )
            }
            Panel::Sessions {
                route,
                list,
                workspace,
                selected,
                scroll,
            } => card
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .child(heading("Sessions"))
                        .when(self.pages.is_empty(), |row| {
                            row.child(button("Settings").on_click(cx.listener(|this, _, w, cx| this.preferences(w, cx))))
                        })
                        .when_some(self.pages.get(self.current).filter(|(_, c)| c.read(cx).route == *route), |row, (_, current)| {
                            let id = current.read(cx).view.id;
                            let action = if current.read(cx).view.watching() {
                                "Take control"
                            } else {
                                "Release"
                            };
                            row.child(
                                button(action)
                                    .flex()
                                    .gap_1()
                                    .items_center()
                                    .whitespace_nowrap()
                                    .text_color(rgb(0xffd69a))
                                    .child(format!("PTY {id}"))
                                    .on_click(cx.listener(|this, _, w, cx| this.change_access(w, cx))),
                            )
                        })
                        .child(
                            button("New shell")
                                .text_color(rgb(crate::SKY))
                                .on_click(cx.listener(|this, _, w, cx| this.open(None, w, cx))),
                        )
                        .child(back(close)),
                )
                .when_some(route.host(), |card, host| {
                    card.child(div().flex().flex_none().items_center().gap_3()
                        .child(div().flex_1().truncate().text_color(rgb(crate::SKY)).child(format!("SSH    {}", host.target)))
                        .child(button("Hosts").on_click(cx.listener(|this, _, w, cx| this.open_hosts(w, cx)))))
                })
                .map(|card| match workspace {
                    Ok(Some(layout)) => card.child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_3()
                            .p_3()
                            .rounded_md()
                            .bg(rgb(0x1a3039))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(div().font_weight(FontWeight::SEMIBOLD).child(tr("Last window")))
                                    .child(div().text_size(px(13.)).text_color(rgb(0xa6b8cf)).child(layout.summary())),
                            )
                            .child(
                                button("Restore    R")
                                    .bg(rgb(crate::SKY))
                                    .text_color(rgb(0x082439))
                                    .hover(|s| s.bg(rgb(0x7dd3fc)))
                                    .on_click(cx.listener(|this, _, w, cx| this.restore(w, cx))),
                            ),
                    ),
                    Ok(None) => card,
                    Err(error) => card.child(div().text_color(rgb(0xffd69a)).child(msg(
                        "Cannot read last-window.json ({}). Open a session below or fix the file and press F5.",
                        &[error],
                    ))),
                })
                .when(list.entries.is_empty(), |s| {
                    s.child(tr("No sessions yet. Choose New shell to start one."))
                })
                .when(!list.entries.is_empty(), |s| {
                    s.child(self.session_rows(route, list, *selected, scroll, cx))
                })
                .child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(rgb(0x9eb3ce))
                        .child(tr(if list.entries.is_empty() {
                            "Ctrl Shift T   New shell"
                        } else if self.pages.is_empty() {
                            "↑ ↓   Choose     Enter   Open     W   Watch     F5   Refresh"
                        } else {
                            "↑ ↓   Choose     Enter   Open     W   Watch     F5   Refresh     Esc   Back"
                        })),
                ),
        };
        root.child(content)
    }
}
