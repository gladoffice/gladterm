//! The panel takes focus away from the entire PTY, including the text input handler.
mod batch;
mod empty;
mod sessions;
use super::{Access, Route, Tabs, wire, workspace::Workspace};
use crate::i18n::{msg, tr};
use batch::{Batch, Confirm};
use gpui::{Context, Div, FontWeight, KeyDownEvent, Window, div, prelude::*, px, rgb};
use sessions::Picker;

pub(super) enum Panel {
    Empty,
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
    Restoring { _job: gpui::Task<()> },
    SaveFailed(String),
    ConfirmSessions(Confirm, &'static str),
    DiscardWindow(usize),
    Detach(super::close::Detach),
    EndTab(std::collections::HashSet<u64>),
    Error(String),
}

pub(super) struct Sessions {
    pub route: Route,
    pub list: wire::SessionList,
    pub(super) workspace: Result<Option<Workspace>, String>,
    pub(super) picker: Box<Picker>,
    error: Option<String>,
}

async fn load_sessions(
    route: &Route,
    startup: bool,
) -> std::io::Result<(wire::SessionList, Result<Option<Workspace>, String>)> {
    let list = wire::SessionList::load(route.path()).await?;
    let workspace = if startup {
        Workspace::load(&list).map_err(|e| e.to_string())
    } else {
        Ok(None)
    };
    Ok((list, workspace))
}

impl wire::SessionList {
    pub(super) fn index_of(&self, id: u64) -> Option<usize> {
        self.entries.binary_search_by_key(&id, |s| s.id).ok()
    }
}

impl Tabs {
    pub(super) fn panel_menu_available(&self, cx: &gpui::App) -> bool {
        match &self.panel {
            Some(Panel::Empty | Panel::Layout(_) | Panel::ViewError(_) | Panel::Error(_)) => true,
            Some(Panel::Preferences(p)) => !p.composing(cx),
            Some(Panel::Hosts(h)) => !h.composing(cx),
            Some(Panel::Find(f)) => !f.input.read(cx).composing(),
            Some(Panel::Titles(t)) => t.rename.is_none() && !t.input.read(cx).composing(),
            Some(Panel::Commands(p)) => p.can_navigate(cx),
            Some(Panel::Plugins(p)) => p.can_navigate(),
            _ => false,
        }
    }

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
            .on_click(cx.listener(|tabs, _, w, cx| match &tabs.panel {
                Some(Panel::Hosts(_)) => tabs.close_hosts(w, cx),
                Some(Panel::Preferences(_)) => tabs.finish_preferences(false, w, cx),
                Some(Panel::ConfirmSessions(..)) => tabs.cancel_confirmation(w, cx),
                Some(Panel::Restoring { .. }) => tabs.browse(w, cx),
                _ => tabs.show(w, cx),
            }))
            .child("×")
    }

    pub(super) fn present(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.app_menu = None;
        self.launcher = Default::default();
        if self.panel.is_none() {
            self.suspend(cx);
        }
        window.set_window_title(tr(match panel {
            Panel::Empty => "GladTerm",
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
            Panel::ConfirmSessions(_, title) => title,
            Panel::EndTab(_) => "GladTerm · End session",
            Panel::Detach(ref request) if request.drafts == 0 => "GladTerm · Close tabs",
            Panel::DiscardWindow(_) | Panel::Detach(_) => "GladTerm · Unsaved drafts",
            Panel::Error(_) => "GladTerm · Connection failed",
        }));
        self.panel = Some(panel);
        window.focus(&self.panel_focus, cx);
        cx.notify();
    }

    pub(super) fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A pending claim, release or new tab can change the layout we're
        // about to save. Keep input suspended until the service responds.
        if matches!(self.panel, Some(Panel::Busy | Panel::Closing)) {
            self.present(Panel::Closing, window, cx);
            return false;
        }
        if self.guard_editor(window, cx) {
            return false;
        }
        let Some((_, active)) = self.pages.get(self.current) else {
            if self.kept_drafts.is_empty() {
                return true;
            }
            self.present(Panel::DiscardWindow(self.kept_drafts.len()), window, cx);
            return false;
        };
        if active.read(cx).composing(cx) {
            active.update(cx, |page, cx| page.status(crate::COMPOSING, cx));
            return false;
        }
        let count = self
            .pages
            .iter()
            .filter(|(_, c)| c.read(cx).reader.has_draft(cx))
            .count()
            + self.kept_drafts.len();
        if count == 0 {
            return self.save_before_close(window, cx);
        }
        if !matches!(self.panel, Some(Panel::DiscardWindow(_) | Panel::Detach(_))) {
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
        let route = self.pages.get(self.current).map_or_else(
            || self.primary.clone(),
            |(_, page)| page.read(cx).route.clone(),
        );
        self.browse_route(route, window, cx);
    }

    fn open_session(
        &mut self,
        resume: Option<(u64, Access)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.connect(resume, super::Placement::FromSessions, w, cx);
    }

    fn hide_sessions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.conceal_sessions();
        self.show(w, cx);
    }

    pub(super) fn focus_sessions(&self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.session_focus, cx);
        w.set_window_title(tr("GladTerm · Sessions"));
        cx.notify();
    }

    fn finish_sessions(&mut self, sessions: Sessions, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.panel, Some(Panel::Closing)) {
            return self.finish_pending(None, w, cx);
        }
        self.display_sessions();
        self.sessions = Some(sessions);
        self.show(w, cx);
        self.focus_sessions(w, cx);
    }

    pub(super) fn sync_sessions(&mut self, cx: &mut Context<Self>) {
        if !self.sessions_visible() {
            self.sessions = None;
            self.session_load = None;
        } else if !self.pages.is_empty() {
            if let Some(s) = &mut self.sessions {
                s.workspace = Ok(None);
            } else {
                self.update_sessions(false, cx);
            }
        }
    }

    fn session_refresh_allowed(&self, cx: &gpui::App) -> bool {
        matches!(self.panel, None | Some(Panel::Empty))
            && self
                .sessions
                .as_ref()
                .is_none_or(|s| s.picker.rename.is_none() && !s.picker.composing(cx))
    }

    pub(super) fn update_sessions(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.session_load.is_some() || !self.session_refresh_allowed(cx) {
            return;
        }
        let route = if let Some(s) = &self.sessions {
            s.route.clone()
        } else if let Some((_, page)) = self.pages.get(self.current) {
            page.read(cx).route.clone()
        } else {
            return;
        };
        self.session_error = None;
        let startup = self.pages.is_empty() && route == self.primary;
        let target = route.clone();
        let job = cx.background_spawn(async move {
            if manual {
                target.ensure().await?;
            }
            load_sessions(&target, startup).await
        });
        self.session_load = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |tabs, cx| {
                tabs.session_load = None;
                if !tabs.session_refresh_allowed(cx) {
                    return;
                }
                let result = result
                    .map_err(|e| e.to_string())
                    .and_then(|(list, workspace)| {
                        if manual {
                            tabs.prune_drafts(&route, &list);
                        }
                        tabs.accept_session_list(route, list, cx)?;
                        if let Some(s) = &mut tabs.sessions {
                            s.workspace = workspace;
                            if manual {
                                s.error = None;
                            }
                        }
                        Ok(())
                    });
                if let Err(error) = result {
                    if let Some(s) = &mut tabs.sessions {
                        s.error = Some(error);
                    } else {
                        tabs.session_error = Some(error);
                    }
                }
                cx.notify();
            });
        }));
    }

    fn accept_session_list(
        &mut self,
        route: Route,
        mut list: wire::SessionList,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.sessions.is_none() {
            self.sessions = Some(self.new_sessions(route, list, Ok(None), None, cx)?);
            self.sync_board(cx);
            return Ok(());
        }
        self.resolve_states(&mut list, cx);
        let s = self.sessions.as_mut().unwrap();
        if list.instance != s.list.instance {
            return Err(
                tr("Session service changed. Detach the old tabs or open a new window.").to_owned(),
            );
        }
        s.picker.refresh(&s.list, &list);
        s.list = list;
        Ok(())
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
        // An existing terminal stays live while the dock reads its session list.
        // Startup and host changes still own the window until connected.
        let in_dock = self.panel.is_none() && !self.pages.is_empty();
        self.session_load = None;
        if !in_dock {
            self.present(Panel::Busy, window, cx);
        }
        let startup = self.pages.is_empty() && route == self.primary;
        let target = route.clone();
        let job = cx.background_spawn(async move {
            target.ensure().await?;
            load_sessions(&target, startup).await
        });
        let load = cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if in_dock {
                    this.session_load = None;
                    if this.panel.is_some() {
                        return;
                    }
                    match result {
                        Ok((list, _)) => {
                            this.prune_drafts(&route, &list);
                            this.session_error = this.accept_session_list(route, list, cx).err();
                        }
                        Err(e) => this.session_error = Some(e.to_string()),
                    }
                    if this.session_focus.is_focused(w) {
                        this.focus_sessions(w, cx);
                    }
                    cx.notify();
                    return;
                }
                let panel = match result {
                    Ok((list, workspace)) => {
                        this.prune_drafts(&route, &list);
                        match this.new_sessions(route, list, workspace, error, cx) {
                            Ok(state) => return this.finish_sessions(state, w, cx),
                            Err(reason) => Panel::Error(reason),
                        }
                    }
                    Err(e) => match route.host() {
                        Some(h) => Panel::Hosts(super::remote::Hosts::failed(h, e, cx)),
                        None => Panel::Error(e.to_string()),
                    },
                };
                this.finish_pending(Some(panel), w, cx);
            });
        });
        if in_dock {
            self.sessions = None;
            self.session_error = None;
            self.session_load = Some(load);
            self.display_sessions();
            self.show(window, cx);
            window.focus(&self.session_focus, cx);
        } else {
            load.detach();
        }
    }

    fn new_sessions(
        &self,
        route: Route,
        mut list: wire::SessionList,
        workspace: Result<Option<Workspace>, String>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<Sessions, String> {
        if self.pages.iter().any(|(_, page)| {
            let page = page.read(cx);
            page.route == route && page.view.instance != list.instance
        }) {
            return Err(
                "Session service changed. Detach the old tabs or open a new window.".into(),
            );
        }
        let current = self
            .pages
            .get(self.current)
            .map(|p| p.1.read(cx))
            .filter(|p| p.route == route);
        let active = current.and_then(|page| list.index_of(page.view.id));
        let error = error.or_else(|| {
            (current.is_some() && active.is_none())
                .then(|| tr("The current session is no longer connected.").to_owned())
        });
        let selected = active
            .or_else(|| {
                list.entries
                    .iter()
                    .position(|s| !s.controlled && s.exit.is_none())
            })
            .unwrap_or(0);
        self.resolve_states(&mut list, cx);
        Ok(Sessions {
            picker: Box::new(Picker::new(&list, selected, cx)),
            route,
            list,
            workspace,
            error,
        })
    }

    fn session_index(&self, route: &Route, id: u64, cx: &Context<Self>) -> Option<usize> {
        self.pages.iter().position(|(_, page)| {
            let page = page.read(cx);
            &page.route == route && page.view.id == id
        })
    }

    fn choose(&mut self, index: usize, watch: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.sessions
        else {
            return;
        };
        if picker.composing(cx) {
            return;
        }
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
            self.open_session(Some((id, access)), window, cx);
        }
    }

    fn can_end(
        &self,
        tab: Option<usize>,
        entry: &wire::Entry,
        instance: &str,
        cx: &Context<Self>,
    ) -> bool {
        // A second SSH alias can reach a session already open through another
        // socket. Only the original route can act on its local controller.
        if self.pages.iter().enumerate().any(|(i, (_, page))| {
            let view = &page.read(cx).view;
            Some(i) != tab && view.id == entry.id && view.instance == instance
        }) {
            return false;
        }
        match tab {
            Some(i) => {
                let page = self.pages[i].1.read(cx);
                !page.view.watching() && !matches!(page.mode, super::Mode::Disconnected)
            }
            None => !entry.controlled,
        }
    }

    fn confirm_end(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.sessions
        else {
            return;
        };
        if picker.composing(cx) {
            return;
        }
        let entry = &list.entries[index];
        if !self.can_end(
            self.session_index(route, entry.id, cx),
            entry,
            &list.instance,
            cx,
        ) {
            return;
        }
        let title = if entry.exit.is_some() {
            "GladTerm · Remove session"
        } else {
            "GladTerm · End session"
        };
        self.present(
            Panel::ConfirmSessions(Confirm::End(index), title),
            window,
            cx,
        );
    }

    fn cancel_confirmation(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show(w, cx);
        self.focus_sessions(w, cx);
    }

    fn panel_key(&mut self, key: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.panel, Some(Panel::Empty)) {
            if self.sessions.is_none() {
                self.empty_key(key, window, cx);
            }
            return;
        }
        if self.search_tab_key(key, window, cx) {
            return;
        }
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
        if matches!(self.panel, Some(Panel::ConfirmSessions(..))) {
            if key.keystroke.modifiers == gpui::Modifiers::default() && !key.is_held {
                match key.keystroke.key.as_str() {
                    "escape" => self.cancel_confirmation(window, cx),
                    "y" => self.confirm_sessions(window, cx),
                    _ => {}
                }
            }
            return;
        }
        if matches!(self.panel, Some(Panel::Detach(_)))
            && !key.is_held
            && key.keystroke.modifiers == gpui::Modifiers::default()
            && key.keystroke.key == "k"
        {
            return self.keep_and_detach(window, cx);
        }
        if matches!(self.panel, Some(Panel::EndTab(_)))
            && !key.is_held
            && key.keystroke.modifiers == gpui::Modifiers::default()
            && key.keystroke.key == "y"
        {
            return self.confirm_end_tab(window, cx);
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
        if key == "escape" && matches!(self.panel, Some(Panel::Restoring { .. })) {
            return self.browse(window, cx);
        }
        if key == "escape" && !matches!(self.panel, Some(Panel::Busy | Panel::Closing)) {
            self.show(window, cx)
        }
    }

    pub(super) fn render_panel(&self, panel: &Panel, cx: &mut Context<Self>) -> Div {
        let ui = self.window_theme(cx).ui();
        let root = div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(gpui::rgba(0x050c184d))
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
            .rounded_xl()
            .shadow_lg();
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
            Panel::Empty if self.sessions.is_some() => {
                return root.bg(rgb(self.window_theme(cx).background.0)).child(
                    div()
                        .size_full()
                        .max_w(px(560.))
                        .my_2()
                        .flex()
                        .flex_col()
                        .bg(rgb(ui.panel))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .p_2()
                                .child(heading("Sessions"))
                                .child(
                                    button("×").on_click(
                                        cx.listener(|t, _, w, cx| t.hide_sessions(w, cx)),
                                    ),
                                ),
                        )
                        .child(self.render_sessions(cx)),
                );
            }
            Panel::Empty => {
                return root
                    .bg(rgb(self.window_theme(cx).background.0))
                    .child(self.empty_actions(cx));
            }
            Panel::Commands(p) => self.render_palette(p, card, cx),
            Panel::Layout(menu) => menu.render(card, cx),
            Panel::Hosts(hosts) => hosts.render(card, self.launchers.is_some(), cx),
            Panel::ViewError(e) => card.child(title("View unavailable").flex_none()).child(
                div()
                    .id("view-error")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(tr(e).to_owned()),
            ),
            Panel::Find(find) => find.render(
                card,
                self.pages[self.current].1.read(cx).view.watching(),
                cx,
            ),
            Panel::Preferences(editor) => editor.render(card, cx),
            Panel::Titles(t) => self.render_titles(t, card, cx),
            Panel::Plugins(picker) => {
                picker.render(card, self.pages[self.current].1.read(cx).view.id, cx)
            }
            Panel::Busy => card.w(gpui::auto()).child(tr("Connecting…")),
            Panel::Closing => card
                .w(gpui::auto())
                .child(tr("Finishing the session change before closing…")),
            Panel::Restoring { .. } => card.child(title("Restoring tabs…    Esc   Cancel")),
            Panel::SaveFailed(e) => card
                .child(title("Could not save this window"))
                .child(tr(e).to_owned())
                .child(tr(
                    "Check your state directory permissions and available space.",
                ))
                .child(
                    actions().child(
                        button("Close without saving")
                            .on_click(cx.listener(|_, _, w, _| w.remove_window())),
                    ),
                ),
            Panel::Error(e) => card
                .child(title("Could not connect"))
                .child(tr(e).to_owned())
                .child(tr("Check the socket and start ./gladterm serve if needed."))
                .child(actions().child(
                    button("Retry list").on_click(cx.listener(|this, _, w, cx| this.browse(w, cx))),
                )),
            Panel::EndTab(keys) => self.render_end_tab(keys, card, cx),
            Panel::Detach(_) | Panel::DiscardWindow(_) => self.render_detach(panel, card, cx),
            Panel::ConfirmSessions(kind, _) => {
                let Sessions {
                    route,
                    list,
                    picker,
                    ..
                } = self.sessions.as_ref().unwrap();
                let (prompt, action, summary, message, warning) = match kind {
                    Confirm::End(selected) => {
                        let entry = &list.entries[*selected];
                        let draft = self.kept_draft(&list.instance, entry.id)
                            || self
                                .session_index(route, entry.id, cx)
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
                        (
                            prompt,
                            action,
                            format!("{session}    ·    {detail}"),
                            tr(message),
                            draft.then(|| tr("The local draft will also be lost.").to_owned()),
                        )
                    }
                    Confirm::EndAll(available) => {
                        let n = available.end.len();
                        let skipped = available.count - n;
                        (
                            if picker.marked.is_some() { "End selected sessions?" } else if picker.filtered() { "End filtered sessions?" } else { "End all eligible sessions?" },
                            picker.end_label(),
                            msg("Sessions to end or remove: {}", &[&n]),
                            tr("This stops running programs and deletes all selected history, including finished sessions, for everyone. Unsaved work may be lost."),
                            (skipped > 0).then(|| msg("Skipped: {}. Sessions with local drafts, read-only tabs and sessions controlled elsewhere stay open.", &[&skipped])),
                        )
                    }
                    Confirm::Attach(ids) => {
                        let n = ids.len();
                        (
                            "Open multiple tabs?",
                            "Open tabs",
                            msg(
                                "New tabs: {}    ·    Total tabs: {}",
                                &[&n, &(self.groups.len() + n)],
                            ),
                            tr(
                                "Each available running session opens in its own tab. Opening many tabs can increase memory use.",
                            ),
                            None,
                        )
                    }
                };
                let host = match route.host() {
                    Some(host) => format!("SSH  {}", host.target),
                    None if self.launchers.is_some() => tr("This computer").to_owned(),
                    None => route.path().to_owned(),
                };
                card.gap_3()
                    .py_3()
                    .child(title(prompt).flex_none())
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_2()
                            .text_color(rgb(ui.link))
                            .child(summary)
                            .when(
                                route.host().is_some() || !matches!(kind, Confirm::End(_)),
                                |row| {
                                    row.child("·").child(
                                        div()
                                            .id("session-host")
                                            .min_w_0()
                                            .flex_1()
                                            .truncate()
                                            .tooltip(super::toolbar::tip(host.clone()))
                                            .child(host),
                                    )
                                },
                            ),
                    )
                    .child(
                        div()
                            .id("session-details")
                            .min_h_0()
                            .overflow_y_scroll()
                            .text_size(crate::theme::ui_text(cx, 14.))
                            .line_height(px(20.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(div().flex_none().child(message))
                            .when_some(warning, |body, warning| {
                                body.child(
                                    div().flex_none().text_color(rgb(ui.warning)).child(warning),
                                )
                            }),
                    )
                    .child(
                        actions()
                            .flex_none()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(rgb(ui.muted))
                                    .child(tr("Y   Confirm     Esc   Cancel")),
                            )
                            .child(button("Cancel").on_click(
                                cx.listener(|this, _, w, cx| this.cancel_confirmation(w, cx)),
                            ))
                            .child(
                                div()
                                    .id("confirm-sessions")
                                    .cursor_pointer()
                                    .rounded_md()
                                    .py_1()
                                    .px_3()
                                    .map(|s| {
                                        if matches!(kind, Confirm::Attach(_)) {
                                            s.bg(rgb(ui.accent))
                                                .text_color(rgb(ui.on_accent))
                                                .hover(|s| s.bg(rgb(ui.accent_hover)))
                                        } else {
                                            s.bg(rgb(0x432733))
                                                .text_color(rgb(0xffb2b5))
                                                .hover(|s| s.bg(rgb(0x61313a)))
                                        }
                                    })
                                    .child(tr(action))
                                    .on_click(
                                        cx.listener(|this, _, w, cx| this.confirm_sessions(w, cx)),
                                    ),
                            ),
                    )
            }
        };
        root.child(content)
    }

    pub(super) fn render_sessions(&self, cx: &Context<Self>) -> Div {
        let ui = self.window_theme(cx).ui();
        let card = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .size_full()
            .overflow_hidden()
            .px_2()
            .bg(rgb(ui.panel))
            .text_size(crate::theme::ui_text(cx, 13.))
            .line_height(px(19.))
            .track_focus(&self.session_focus)
            .capture_key_down(cx.listener(|t, key: &KeyDownEvent, w, cx| {
                if t.sessions.is_some() {
                    t.session_key(key, w, cx);
                } else if key.keystroke.key == "escape" {
                    t.hide_sessions(w, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|t, _, w, cx| {
                    if !t.session_focus.contains_focused(w, cx) {
                        t.focus_sessions(w, cx);
                    }
                }),
            );
        let Some(Sessions {
            route,
            list,
            workspace,
            picker,
            error,
            ..
        }) = &self.sessions
        else {
            if let Some(err) = &self.session_error {
                return card.child(err.clone()).child(
                    div()
                        .id("retry-sessions")
                        .text_color(rgb(ui.link))
                        .cursor_pointer()
                        .child(tr("Retry list"))
                        .on_click(cx.listener(|t, _, w, cx| t.browse(w, cx))),
                );
            }
            return card.child(tr("Connecting…"));
        };
        let button = |label: &'static str| {
            div()
                .id(label)
                .cursor_pointer()
                .rounded_md()
                .py_1()
                .px_2()
                .bg(rgb(ui.control))
                .hover(|s| s.bg(rgb(ui.hover)))
                .child(tr(label))
        };
        let actions = || div().flex().justify_end().items_center().gap_1();
        if let Some(rename) = &picker.rename {
            return self.render_session_rename(rename, list, card, cx);
        }
        card.py_2().gap_1()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .child(button("Refresh").on_click(cx.listener(|t,_,_,cx| t.update_sessions(true,cx))))
                        .child(div().flex_1())
                        .when(self.pages.is_empty(), |row| {
                            row.child(button("Settings").on_click(cx.listener(|this, _, w, cx| this.preferences(w, cx))))
                        })
                        .when_some(self.access_target(route,list,cx), |row, current| {
                            let id = current.view.id;
                            let action = if current.view.watching() {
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
                                    .tooltip(super::toolbar::tip(format!("{}  ·  A", msg("Session {}", &[&id]))))
                                    .on_click(cx.listener(|this, _, w, cx| this.change_access(w, cx))),
                            )
                        })
                        .child(
                            button("New shell")
                                .text_color(rgb(ui.link))
                                .on_click(cx.listener(|this, _, w, cx| this.open_session(None, w, cx))),
                        ),
                )
                .when(route.host().is_none() && self.pages.get(self.current).is_some_and(|(_,p)| p.read(cx).route!=*route),|card|card.child(div().text_color(rgb(ui.link)).child(tr("This computer"))))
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
                    s.child(picker.controls(list,cx)).child(self.session_rows(route, list, picker, cx))
                })
                .map(|card| if list.entries.is_empty() {
                    card.child(div().text_size(px(13.)).text_color(rgb(ui.muted)).child(tr("Ctrl Shift T   New shell")))
                } else {
                    if picker.marked.as_ref().is_some_and(|marked| marked.is_empty()) {
                        return card.child(actions().flex_none().text_size(px(13.))
                            .child(msg("{} selected", &[&0]))
                            .child(button("Clear").on_click(cx.listener(|tabs, _, w, cx| {
                                if let Some(s) = &mut tabs.sessions {
                                    s.picker.marked = None;
                                    tabs.focus_sessions(w, cx);
                                }
                            }))));
                    }
                    let available = self.available(route,list,picker,cx);
                    let selected = picker.marked.as_ref().map_or(0, |marked| marked.len());
                    let end = available.end.len();
                    let attach = available.attach.len();
                    let hint = if self.pages.is_empty() {
                        "↑ ↓   Choose     Enter   Open     W   Watch     F5   Refresh"
                    } else {
                        "↑ ↓   Choose     Enter   Open     W   Watch     F5   Refresh     Esc   Back"
                    };
                    card.child(actions().flex_none().text_size(px(13.))
                        .child(div().id("session-keys").flex_1().min_w_0().truncate()
                            .text_color(rgb(ui.muted)).tooltip(super::toolbar::tip(tr(hint)))
                            .child(if picker.marked.is_none() {
                                format!("W {}  F5 {}",tr("Watch"),tr("Refresh"))
                            } else if available.count==selected {
                                msg("{} selected",&[&available.count])
                            } else {
                                msg("{} selected · {} hidden",&[&available.count,&(selected-available.count)])
                            }))
                        .child(button(if picker.marked.is_none() {"Attach available"} else {"Attach selected"})
                            .flex().items_center().gap_1().whitespace_nowrap()
                            .child(format!("({attach})"))
                            .tooltip(super::toolbar::tip(tr("Alt+A   Open detached running sessions in new tabs.")))
                            .when(attach == 0, |s| s.cursor_default().text_color(rgb(ui.muted)))
                            .when(attach > 0, |s| s.text_color(rgb(ui.link)).on_click(cx.listener(|tabs, _, w, cx| tabs.request_batch(Batch::Attach, w, cx)))))
                        .child(button(picker.end_label())
                            .flex().items_center().gap_1().whitespace_nowrap()
                            .child(format!("({end})"))
                            .tooltip(super::toolbar::tip(tr("Alt+Delete   Skip local drafts, read-only tabs and sessions controlled elsewhere.")))
                            .when(end == 0, |s| s.cursor_default().text_color(rgb(ui.muted)))
                            .when(end > 0, |s| s.text_color(rgb(ui.error)).on_click(cx.listener(|tabs, _, w, cx| tabs.request_batch(Batch::EndAll, w, cx))))))
                })
    }
}
