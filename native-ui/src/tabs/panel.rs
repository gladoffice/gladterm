//! The panel takes focus away from the entire PTY, including the text input handler.
mod batch;
use super::{Access, Route, Tabs, wire, workspace::Workspace};
use crate::i18n::{msg, tr};
use batch::{Available, Confirm};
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
        available: Available,
        confirming: Option<Confirm>,
        error: Option<String>,
    },
    DiscardWindow(usize),
    Detach(super::close::Detach),
    Error(String),
}

impl Tabs {
    pub(super) fn panel_close(cx: &Context<Self>) -> gpui::Stateful<Div> {
        let ui = crate::theme::Theme::get(cx).ui();
        div()
            .id("close-panel")
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded_md()
            .text_size(px(19.))
            .text_color(rgb(ui.muted))
            .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
            .cursor_pointer()
            .tooltip(super::toolbar::tip(tr("Close")))
            .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|tabs, _, w, cx| match tabs.panel {
                Some(Panel::Hosts(_)) => tabs.close_hosts(w, cx),
                Some(Panel::Preferences(_)) => tabs.finish_preferences(false, w, cx),
                Some(Panel::Sessions {
                    confirming: Some(_),
                    ..
                }) => tabs.cancel_confirmation(w, cx),
                Some(Panel::Restoring { .. }) => tabs.browse(w, cx),
                _ => tabs.show(w, cx),
            }))
            .child("×")
    }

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
            Panel::Detach(ref request) if request.drafts == 0 => "GladTerm · Close tabs",
            Panel::DiscardWindow(_) | Panel::Detach(_) => "GladTerm · Unsaved drafts",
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
        if !matches!(self.panel, Some(Panel::DiscardWindow(_) | Panel::Detach(_))) {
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
        self.refresh_sessions(route, None, window, cx);
    }

    fn refresh_sessions(
        &mut self,
        route: Route,
        error: Option<String>,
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
                    Ok((list, workspace)) => this.session_panel(route, list, workspace, error, cx),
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
        error: Option<String>,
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
            available: self.available(&route, &list, cx),
            route,
            list,
            workspace,
            selected,
            scroll,
            confirming: None,
            error,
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

    fn can_end(&self, tab: Option<usize>, entry: &wire::Entry, cx: &Context<Self>) -> bool {
        match tab {
            Some(i) => {
                let page = self.pages[i].1.read(cx);
                !page.view.watching() && !matches!(page.mode, super::Mode::Disconnected)
            }
            None => !entry.controlled,
        }
    }

    fn confirm_end(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Sessions { route, list, .. }) = &self.panel else {
            return;
        };
        let entry = &list.entries[index];
        if !self.can_end(self.session_index(route, entry.id, cx), entry, cx) {
            return;
        }
        window.set_window_title(tr(if entry.exit.is_some() {
            "GladTerm · Remove session"
        } else {
            "GladTerm · End session"
        }));
        if let Some(Panel::Sessions {
            selected,
            confirming,
            ..
        }) = &mut self.panel
        {
            *selected = index;
            *confirming = Some(Confirm::End);
        }
        cx.notify();
    }

    fn cancel_confirmation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Panel::Sessions { confirming, .. }) = &mut self.panel {
            *confirming = None;
            window.set_window_title(tr("GladTerm · Sessions"));
            cx.notify();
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
        if matches!(
            self.panel,
            Some(Panel::Sessions {
                confirming: Some(_),
                ..
            })
        ) {
            if key.keystroke.modifiers == gpui::Modifiers::default() && !key.is_held {
                match key.keystroke.key.as_str() {
                    "escape" => self.cancel_confirmation(window, cx),
                    "y" => self.confirm_sessions(window, cx),
                    _ => {}
                }
            }
            return;
        }
        if matches!(self.panel, Some(Panel::Sessions { .. })) {
            use gladterm_control::Action as Cmd;
            if key.keystroke.modifiers == gpui::Modifiers::alt() && !key.is_held {
                match key.keystroke.key.as_str() {
                    "a" => return self.request_batch(Confirm::Attach, window, cx),
                    "delete" => return self.request_batch(Confirm::EndAll, window, cx),
                    _ => {}
                }
            }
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
                "delete" => {
                    let i = *selected;
                    return self.confirm_end(i, window, cx);
                }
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
        let ui = crate::theme::Theme::get(cx).ui();
        let mut rows = div()
            .id("session-list")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(scroll);
        for (i, entry) in list.entries.iter().enumerate() {
            let tab = self.session_index(route, entry.id, cx);
            let draft = tab.is_some_and(|t| self.pages[t].1.read(cx).reader.has_draft(cx));
            let harness = entry
                .agent
                .as_deref()
                .and_then(crate::chat::Harness::lookup);
            let chat = tab.and_then(|i| self.pages[i].1.read(cx).chat.as_ref());
            let name = harness
                .map(|h| h.title())
                .or_else(|| chat.map(|c| c.harness.title.as_str()))
                .or(entry.agent.as_deref());
            let detail = if entry.exit.is_some() {
                tr("Finished").to_owned()
            } else {
                format!("PID  {}", entry.pid)
            };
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
                    .when(i == selected, |s| s.bg(rgb(ui.selected)))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .on_click(cx.listener(move |this, _, w, cx| this.choose(i, false, w, cx)))
                    .child(
                        div()
                            .w(px(110.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(msg("Session {}", &[&entry.id])),
                    )
                    .when_some(
                        harness
                            .map(|h| h.mark(18.))
                            .or_else(|| chat.map(|c| c.harness.mark(18.))),
                        |row, mark| row.child(mark),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_color(rgb(ui.muted))
                            .child(match name {
                                Some(name) => format!("{name}  ·  {detail}"),
                                None => detail,
                            }),
                    )
                    .when(draft, |s| {
                        s.child(div().text_color(rgb(ui.warning)).child(tr("Draft")))
                    })
                    .child(
                        div()
                            .text_color(rgb(if tab.is_none() && entry.controlled {
                                ui.warning
                            } else {
                                ui.link
                            }))
                            .child(tr(action)),
                    )
                    .when(self.can_end(tab, entry, cx), |row| {
                        row.child(
                            div()
                                .id(("end-session", i))
                                .rounded_md()
                                .px_2()
                                .py_1()
                                .bg(rgb(0x432733))
                                .hover(|s| s.bg(rgb(0x61313a)))
                                .text_color(rgb(0xffb2b5))
                                .child(tr(if entry.exit.is_some() {
                                    "Remove"
                                } else {
                                    "End"
                                }))
                                .on_click(cx.listener(move |this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.confirm_end(i, w, cx);
                                })),
                        )
                    }),
            );
        }
        rows
    }

    pub(super) fn render_panel(&self, panel: &Panel, cx: &mut Context<Self>) -> Div {
        let ui = self.window_theme(cx).ui();
        let root = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .px_5()
            .py(px(crate::BAR))
            .track_focus(&self.panel_focus)
            .capture_key_down(cx.listener(Self::panel_key))
            .font_family(cx.global::<crate::theme::Preferences>().ui_family.clone())
            .text_size(crate::theme::ui_text(cx, 15.))
            .line_height(px(22.))
            .text_color(rgb(ui.text));

        let card = div()
            .w_full()
            .max_w(px(560.))
            .max_h_full()
            .flex()
            .flex_col()
            .p_5()
            .gap_4()
            .border_1()
            .border_color(rgb(ui.border))
            .bg(rgb(ui.panel))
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
                .bg(rgb(ui.control))
                .hover(|s| s.bg(rgb(ui.hover)))
                .child(tr(label))
        };
        let title = |label| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(heading(label))
                .child(Self::panel_close(cx))
        };
        let actions = || div().flex().justify_end().items_center().gap_3();
        let content = match panel {
            Panel::Commands(p)=>self.render_palette(p,card,cx),
            Panel::Layout(menu)=>menu.render(card,cx),
            Panel::Hosts(hosts)=>hosts.render(card, self.launchers.is_some(), cx),
            Panel::ViewError(e)=>card.child(title("View unavailable")).child(tr(e).to_owned()),
            Panel::Find(find) => find.render(card,self.pages[self.current].1.read(cx).view.watching(),cx),
            Panel::Preferences(editor) => editor.render(card, cx),
            Panel::Titles(t) => self.render_titles(t,card,cx),
            Panel::Plugins(picker) => picker.render(card, self.pages[self.current].1.read(cx).view.id, cx),
            Panel::Busy => return root.child(tr("Connecting…")),
            Panel::Closing => return root.child(tr("Finishing the session change before closing…")),
            Panel::Restoring { .. } => card.child(title("Restoring tabs…    Esc   Cancel")),
            Panel::SaveFailed(e) => card
                .child(title("Could not save this window"))
                .child(tr(e).to_owned())
                .child(tr("Check your state directory permissions and available space."))
                .child(actions().child(
                    button("Close without saving").on_click(cx.listener(|_, _, w, _| w.remove_window())),
                )),
            Panel::Error(e) => card
                .child(title("Could not connect"))
                .child(tr(e).to_owned())
                .child(tr("Check the socket and start ./gladterm serve if needed."))
                .child(actions().child(
                    button("Retry list").on_click(cx.listener(|this, _, w, cx| this.browse(w, cx))),
                )),
            Panel::Detach(_) | Panel::DiscardWindow(_) => self.render_detach(panel, card, cx),
            Panel::Sessions { route, list, selected, confirming: Some(kind), available, .. } => {
                let (prompt, action, summary, message, warning) = match kind {
                    Confirm::End => {
                        let entry = &list.entries[*selected];
                        let draft = self.session_index(route, entry.id, cx)
                            .is_some_and(|t| self.pages[t].1.read(cx).reader.has_draft(cx));
                        let (prompt, detail, message, action) = if entry.exit.is_some() {
                            (
                                "Remove finished session?",
                                tr("Finished").to_owned(),
                                "This deletes the finished session and its terminal history for everyone.",
                                "Remove session",
                            )
                        } else {
                            (
                                "End session?",
                                format!("PID  {}", entry.pid),
                                "This stops the program and deletes its terminal history for everyone. Unsaved work may be lost.",
                                "End session",
                            )
                        };
                        let session = msg("Session {}", &[&entry.id]);
                        (prompt, action, format!("{session}    ·    {detail}"), tr(message),
                            draft.then(|| tr("The local draft will also be lost.").to_owned()))
                    }
                    Confirm::EndAll => {
                        let n = available.end.len();
                        let skipped = list.entries.len() - n;
                        (
                            "End all eligible sessions?",
                            "End all",
                            msg("Sessions to end or remove: {}", &[&n]),
                            tr("This stops running programs and deletes all selected history, including finished sessions, for everyone. Unsaved work may be lost."),
                            (skipped > 0).then(|| msg("Skipped: {}. Sessions with local drafts, read-only tabs and sessions controlled elsewhere stay open.", &[&skipped])),
                        )
                    }
                    Confirm::Attach => {
                        let n = available.attach.len();
                        (
                            "Open multiple tabs?",
                            "Open tabs",
                            msg("New tabs: {}    ·    Total tabs: {}", &[&n, &(self.groups.len() + n)]),
                            tr("Each available running session opens in its own tab. Opening many tabs can increase memory use."),
                            None,
                        )
                    }
                };
                let host = match route.host() {
                    Some(host) => format!("SSH  {}", host.target),
                    None if self.launchers.is_some() => tr("This computer").to_owned(),
                    None => route.path().to_owned(),
                };
                card.gap_3().py_3().child(title(prompt).flex_none())
                    .child(div().flex().flex_none().items_center().gap_2().text_color(rgb(ui.link))
                        .child(summary)
                        .when(route.host().is_some() || !matches!(kind, Confirm::End), |row| {
                            row.child("·").child(div().id("session-host").min_w_0().flex_1().truncate()
                                .tooltip(super::toolbar::tip(host.clone())).child(host))
                        }))
                    .child(div().id("session-details").min_h_0().overflow_y_scroll()
                        .text_size(crate::theme::ui_text(cx, 14.)).line_height(px(20.))
                        .flex().flex_col().gap_2()
                        .child(div().flex_none().child(message))
                        .when_some(warning, |body, warning| body.child(div().flex_none().text_color(rgb(ui.warning)).child(warning))))
                    .child(actions().flex_none()
                        .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(rgb(ui.muted))
                            .child(tr("Y   Confirm     Esc   Cancel")))
                        .child(button("Cancel").on_click(cx.listener(|this, _, w, cx| this.cancel_confirmation(w, cx))))
                        .child(div()
                            .id("confirm-sessions")
                            .cursor_pointer()
                            .rounded_md()
                            .py_1()
                            .px_3()
                            .map(|s| if matches!(kind, Confirm::Attach) {
                                s.bg(rgb(ui.accent)).text_color(rgb(ui.on_accent)).hover(|s| s.bg(rgb(ui.accent_hover)))
                            } else {
                                s.bg(rgb(0x432733)).text_color(rgb(0xffb2b5)).hover(|s| s.bg(rgb(0x61313a)))
                            })
                            .child(tr(action))
                            .on_click(cx.listener(|this, _, w, cx| this.confirm_sessions(w, cx)))))
            }
            Panel::Sessions {
                route,
                list,
                workspace,
                selected,
                scroll,
                error,
                available,
                ..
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
                                    .text_color(rgb(ui.warning))
                                    .child(msg("Session {}", &[&id]))
                                    .on_click(cx.listener(|this, _, w, cx| this.change_access(w, cx))),
                            )
                        })
                        .child(
                            button("New shell")
                                .text_color(rgb(ui.link))
                                .on_click(cx.listener(|this, _, w, cx| this.open(None, w, cx))),
                        )
                        .child(Self::panel_close(cx)),
                )
                .when_some(route.host(), |card, host| {
                    card.child(div().flex().flex_none().items_center().gap_3()
                        .child(div().flex_1().truncate().text_color(rgb(ui.link)).child(format!("SSH    {}", host.target)))
                        .child(button("Hosts").on_click(cx.listener(|this, _, w, cx| this.open_hosts(w, cx)))))
                })
                .when_some(error.as_ref(), |card, text| {
                    card.child(div().text_color(rgb(ui.error)).child(text.clone()))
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
                            .bg(rgb(ui.selected))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(div().font_weight(FontWeight::SEMIBOLD).child(tr("Last window")))
                                    .child(div().text_size(px(13.)).text_color(rgb(ui.muted)).child(layout.summary())),
                            )
                            .child(
                                button("Restore    R")
                                    .bg(rgb(ui.accent))
                                    .text_color(rgb(ui.on_accent))
                                    .hover(|s| s.bg(rgb(ui.accent_hover)))
                                    .on_click(cx.listener(|this, _, w, cx| this.restore(w, cx))),
                            ),
                    ),
                    Ok(None) => card,
                    Err(error) => card.child(div().text_color(rgb(ui.warning)).child(msg(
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
                .map(|card| if list.entries.is_empty() {
                    card.child(div().text_size(px(13.)).text_color(rgb(ui.muted)).child(tr("Ctrl Shift T   New shell")))
                } else {
                    let end = available.end.len();
                    let attach = available.attach.len();
                    let hint = if self.pages.is_empty() {
                        "↑ ↓   Choose     Enter   Open     W   Watch     F5   Refresh"
                    } else {
                        "↑ ↓   Choose     Enter   Open     W   Watch     F5   Refresh     Esc   Back"
                    };
                    card.child(actions().flex_none().text_size(px(13.))
                        .child(button("End all")
                            .flex().items_center().gap_1().whitespace_nowrap()
                            .child(format!("({end})"))
                            .tooltip(super::toolbar::tip(tr("Alt+Delete   Skip local drafts, read-only tabs and sessions controlled elsewhere.")))
                            .when(end == 0, |s| s.cursor_default().text_color(rgb(ui.muted)))
                            .when(end > 0, |s| s.text_color(rgb(ui.error)).on_click(cx.listener(|tabs, _, w, cx| tabs.request_batch(Confirm::EndAll, w, cx)))))
                        .child(div().id("session-keys").flex_1().min_w_0().truncate().text_center()
                            .text_color(rgb(ui.muted)).tooltip(super::toolbar::tip(tr(hint)))
                            .child(tr("W   Watch     F5   Refresh")))
                        .child(button("Attach available")
                            .flex().items_center().gap_1().whitespace_nowrap()
                            .child(format!("({attach})"))
                            .tooltip(super::toolbar::tip(tr("Alt+A   Open detached running sessions in new tabs.")))
                            .when(attach == 0, |s| s.cursor_default().text_color(rgb(ui.muted)))
                            .when(attach > 0, |s| s.text_color(rgb(ui.link)).on_click(cx.listener(|tabs, _, w, cx| tabs.request_batch(Confirm::Attach, w, cx))))))
                }),
        };
        root.child(content)
    }
}
