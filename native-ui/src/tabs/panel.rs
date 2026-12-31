//! The panel takes focus away from the entire PTY, including the text input handler.
mod batch;
mod edits;
mod sessions;
use super::{
    Access, Client, Close, Route, Tabs, docks::Item, session_line::About, titles::Mark,
    unsaved::Work, wire,
};
use crate::{
    button::{first_stop, step, stop},
    i18n::{msg, tr},
    speech::Spoken,
};
use batch::{Batch, Confirm};
use gpui::{
    Context, Div, FontWeight, KeyDownEvent, Role, SharedString, Stateful, Window, div, prelude::*,
    px, rgb,
};
use sessions::Picker;
pub(crate) use sessions::entry_name;
use std::collections::{HashMap, HashSet};

/// A wait shows only after this time.
pub(super) const QUIET: std::time::Duration = std::time::Duration::from_millis(200);

pub(super) enum Panel {
    ViewError(String),
    Titles(super::titles::Titles),
    Busy,
    Closing,
    SaveFailed(String),
    ConfirmSessions(Confirm, &'static str),
    CheckingClose {
        _task: gpui::Task<()>,
    },
    ChooseClose(super::close::Choice),
    Unsaved(edits::Unsaved),
    DiscardWindow(Vec<Work>),
    Detach(super::close::Detach),
    EndTab(HashSet<u64>),
    /// The connection or the last layout failed. Whether to check the socket.
    Error(String, bool),
    /// What did not work although the connection is fine, and the reason.
    Refused(String, String),
}

#[test]
fn stale_prompt_closes_with_the_last_sessions_view() {
    for action in [
        Confirm::End(0),
        Confirm::EndAll(Default::default()),
        Confirm::Attach(vec![1]),
    ] {
        let panel = Panel::ConfirmSessions(action, "Sessions");
        assert!(!panel.lost_view(true, [1]));
        assert!(panel.lost_view(false, [1]));
    }
}

impl Panel {
    // A command can finish removing panes while a question is open.
    pub(super) fn lost_view(
        &self,
        sessions: bool,
        terminals: impl IntoIterator<Item = u64>,
    ) -> bool {
        match self {
            Self::ConfirmSessions(..) => !sessions,
            Self::ChooseClose(choice) => choice.missing_terminal(terminals),
            _ => false,
        }
    }

    /// The service and the launcher give their own reasons as `Other`. Every
    /// other kind comes from the connection.
    pub(super) fn failed(what: String, error: &std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::Other {
            Self::Refused(what, error.to_string())
        } else {
            Self::Error(error.to_string(), true)
        }
    }

    fn title(&self) -> SharedString {
        let title: &'static str = match self {
            Self::ViewError(_) => "GladTerm · View",
            Self::Titles(_) => "GladTerm · Rename tab",
            Self::Busy => "GladTerm · Connecting",
            Self::Closing | Self::CheckingClose { .. } => "GladTerm · Closing",
            Self::SaveFailed(_) => "GladTerm · Save failed",
            Self::ConfirmSessions(_, title) => title,
            Self::ChooseClose(choice) => choice.title(),
            Self::Unsaved(_) => "GladTerm · Unsaved changes",
            Self::EndTab(_) => "GladTerm · End session",
            Self::Detach(request) if request.drafts.is_empty() => "GladTerm · Close tabs",
            Self::DiscardWindow(_) | Self::Detach(_) => "GladTerm · Unsaved drafts",
            Self::Error(..) => "GladTerm · Connection failed",
            Self::Refused(what, _) => return msg("GladTerm · {}", &[what]).into(),
        };
        tr(title).into()
    }

    /// It goes away by itself.
    fn waits(&self) -> bool {
        matches!(self, Self::Busy | Self::Closing)
    }

    /// Whether Tab and the arrows move between the buttons.
    fn has_buttons(&self) -> bool {
        self.starts_on_button() || matches!(self, Self::SaveFailed(_))
    }

    /// The first button loses nothing, so the keyboard starts there.
    fn starts_on_button(&self) -> bool {
        matches!(
            self,
            Self::ConfirmSessions(..)
                | Self::DiscardWindow(_)
                | Self::Detach(_)
                | Self::EndTab(_)
                | Self::Error(..)
        )
    }
}

pub(super) struct Sessions {
    pub route: Route,
    pub list: wire::SessionList,
    // Commands act on the focused picker. Each other pane retains its own
    // search field, focus handle, selection and scroll position.
    active: Option<u64>,
    picker: Box<Picker>,
    parked: HashMap<u64, Box<Picker>>,
    error: Option<String>,
    /// Sessions that changed their folder while the list was in use. The folder
    /// and the project by session number, for when nobody is in the list.
    moved: HashMap<u64, Place>,
    /// The last refresh ran out of sight and did not ask for current folders.
    unplaced: bool,
}

type Place = (Option<String>, Option<String>);

/// Show each session in the place it had, and note where it is now. The new list
/// has no places if it was read out of sight or comes from an older service.
fn hold_places(old: &[wire::Entry], new: &mut [wire::Entry], moved: &mut HashMap<u64, Place>) {
    let mut before = std::mem::take(moved);
    for entry in new {
        let Ok(i) = old.binary_search_by_key(&entry.id, |e| e.id) else {
            continue;
        };
        let shown = (old[i].current.clone(), old[i].project.clone());
        let now = (entry.current.take(), entry.project.take());
        // A finished program has no folder. It stays where it was last seen.
        let now = now.0.is_some().then_some(now);
        if let Some(place) = now.or_else(|| before.remove(&entry.id))
            && place != shown
        {
            moved.insert(entry.id, place);
        }
        (entry.current, entry.project) = shown;
    }
}

/// A session without an answer, such as a finished one, keeps the last place.
fn keep_places(old: &[wire::Entry], new: &mut [wire::Entry], moved: &mut HashMap<u64, Place>) {
    let mut moved = std::mem::take(moved);
    for entry in new.iter_mut().filter(|entry| entry.current.is_none()) {
        let shown = old.binary_search_by_key(&entry.id, |e| e.id).ok();
        let shown = shown.map(|i| (old[i].current.clone(), old[i].project.clone()));
        if let Some(place) = moved.remove(&entry.id).or(shown) {
            (entry.current, entry.project) = place;
        }
    }
}

impl Sessions {
    fn picker_for(&self, id: u64) -> Option<&Picker> {
        if self.active == Some(id) {
            Some(&self.picker)
        } else {
            self.parked.get(&id).map(Box::as_ref)
        }
    }

    pub(super) fn rebuild_pickers(&mut self) {
        self.picker.rebuild(&self.list);
        for picker in self.parked.values_mut() {
            picker.rebuild(&self.list);
        }
    }

    fn new_picker(&self, cx: &mut Context<Tabs>) -> Box<Picker> {
        let selected = self
            .picker
            .rows
            .get(self.picker.cursor)
            .copied()
            .unwrap_or(0);
        Box::new(Picker::new(&self.list, selected, cx.focus_handle(), cx))
    }
}

// Everything the Sessions panes share in one window. The focus handle exists
// before the first list arrives and then follows the active picker.
pub(super) struct SessionState {
    pub view: Option<Sessions>,
    pub focus: gpui::FocusHandle,
    pub load: Option<gpui::Task<()>>,
    /// Loads the list or connects the tab behind [`Panel::Busy`]. Escape cancels it.
    pub browse: Option<gpui::Task<()>>,
    /// Gives up the SSH connection for a tab that opens again. The rest of that
    /// work goes on and ends the panel.
    pub dial: Option<async_channel::Sender<()>>,
    // Only for a failure before the first list. Later ones belong to the view.
    pub error: Option<String>,
}

impl SessionState {
    pub fn new(cx: &mut Context<Tabs>) -> Self {
        Self {
            view: None,
            focus: cx.focus_handle(),
            load: None,
            browse: None,
            dial: None,
            error: None,
        }
    }

    pub(super) fn release(&mut self) {
        self.view = None;
        self.load = None;
    }

    fn fail(&mut self, error: String) {
        if let Some(s) = &mut self.view {
            s.error = Some(error);
        } else {
            self.error = Some(error);
        }
    }

    fn active(&self) -> Option<u64> {
        self.view.as_ref()?.active
    }

    /// The search fields keep their placeholder, so a new language replaces it.
    pub fn translate(&self, cx: &mut gpui::App) {
        if let Some(s) = &self.view {
            s.picker.translate(cx);
            s.parked.values().for_each(|p| p.translate(cx));
        }
    }

    pub fn composing(&self, cx: &gpui::App) -> bool {
        self.view
            .as_ref()
            .is_some_and(|s| s.picker.composing(cx) || s.parked.values().any(|p| p.composing(cx)))
    }

    /// Whether the search field of the list has the focus.
    pub fn searching(&self, w: &Window, cx: &gpui::App) -> bool {
        let view = self.view.as_ref();
        view.is_some_and(|s| s.picker.search.read(cx).focus.is_focused(w))
    }

    pub fn activate(&mut self, id: u64, cx: &mut Context<Tabs>) {
        let Some(s) = &mut self.view else { return };
        if s.active == Some(id) {
            return;
        }
        if let Some(previous) = s.active.replace(id) {
            let next = s.parked.remove(&id).unwrap_or_else(|| s.new_picker(cx));
            s.parked
                .insert(previous, std::mem::replace(&mut s.picker, next));
            self.focus = s.picker.focus.clone();
        }
    }

    fn sync_pickers(&mut self, ids: &[u64], preferred: Option<u64>, cx: &mut Context<Tabs>) {
        let Some(s) = &mut self.view else { return };
        let Some(&first) = ids.first() else { return };
        if s.active.is_none_or(|id| !ids.contains(&id)) {
            let id = preferred.filter(|id| ids.contains(id)).unwrap_or(first);
            self.activate(id, cx);
        }
        let s = self.view.as_mut().unwrap();
        s.parked.retain(|id, _| ids.contains(id));
        for &id in ids {
            if s.picker_for(id).is_none() {
                let picker = s.new_picker(cx);
                s.parked.insert(id, picker);
            }
        }
    }
}

impl wire::SessionList {
    pub(super) fn index_of(&self, id: u64) -> Option<usize> {
        self.entries.binary_search_by_key(&id, |s| s.id).ok()
    }
}

impl Tabs {
    pub(super) fn panel_close(cx: &Context<Self>) -> Stateful<Div> {
        let ui = crate::theme::Theme::get(cx).ui();
        div()
            .id("close-panel")
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded_md()
            .role(Role::Button)
            .aria_label(tr("Close"))
            .text_color(rgb(ui.muted))
            .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
            .cursor_pointer()
            .tooltip(super::toolbar::tip(tr("Close")))
            .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|tabs, _, w, cx| match &tabs.panel {
                Some(Panel::ConfirmSessions(..)) => tabs.cancel_confirmation(w, cx),
                Some(Panel::Unsaved(_)) => tabs.resolve_edits(0, w, cx),
                _ => tabs.dismiss_panel(w, cx),
            }))
            .child(crate::icon!("x", 16.))
    }

    /// Cancel a panel. The keyboard returns to the view that had it.
    pub(super) fn dismiss_panel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let previous = self.panel_return.take();
        // The key that did this must not repeat in the terminal.
        self.swallow_held = true;
        self.show(w, cx);
        if let Some(previous) = previous.filter(|focus| focus.is_rendered(w)) {
            w.focus(&previous, cx);
            if let Some(item) = self.focused_tool(w, cx) {
                self.activate_tool(&item, cx);
            }
            if self.sessions.focus.contains_focused(w, cx) {
                w.set_window_title(tr("GladTerm · Sessions"));
            }
        }
    }

    pub(super) fn present(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_menu(window, cx);
        self.close_launcher(window, cx);
        self.leave_bars(window, cx);
        if self.panel.is_none() {
            // The terminal gets the keyboard back without this.
            let docked = self.focused_tool(window, cx).is_some();
            self.panel_return = window.focused(cx).filter(|_| docked);
            self.drag = None;
            if let Some((_, page)) = self.active_page() {
                page.update(cx, |p, cx| p.blur(cx));
            }
        }
        let shown = self.panel_delay.is_none() && self.waiting();
        self.panel_delay = if panel.waits() && !shown {
            // Most waits end at once. Showing them would only flicker.
            Some(cx.spawn_in(window, async move |this, cx| {
                async_io::Timer::after(QUIET).await;
                let _ = this.update_in(cx, |tabs, w, cx| {
                    tabs.panel_delay = None;
                    if let Some(panel) = &tabs.panel {
                        w.set_window_title(&panel.title());
                        cx.notify();
                    }
                });
            }))
        } else {
            window.set_window_title(&panel.title());
            None
        };
        self.panel_motion = Default::default();
        let focus = if panel.starts_on_button() {
            &self.panel_first
        } else {
            &self.panel_focus
        };
        window.focus(focus, cx);
        self.panel = Some(panel);
        self.search.cancel_typing();
        cx.notify();
    }

    pub(super) fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.quitting = false;
        self.agreed.clear();
        self.check_window_close(window, cx)
    }

    /// The same for the command that quits, which the questions then name.
    #[cfg(target_os = "macos")]
    pub(super) fn should_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.quitting = true;
        self.agreed.clear();
        self.check_window_close(window, cx)
    }

    fn cancel_dial(&mut self) -> bool {
        let dial = self.sessions.dial.take();
        dial.is_some_and(|cancel| cancel.try_send(()).is_ok())
    }

    fn check_window_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.dialog.is_some()
            || matches!(
                self.panel,
                Some(
                    Panel::CheckingClose { .. }
                        | Panel::ChooseClose(_)
                        | Panel::Unsaved(_)
                        | Panel::DiscardWindow(_)
                )
            )
        {
            return false;
        }
        if self.search_saving(cx) {
            return false;
        }
        // Nothing changes if a connection is given up, and it can wait for a person.
        if matches!(self.panel, Some(Panel::Busy)) && self.sessions.browse.take().is_some() {
            self.dismiss_panel(window, cx);
        }
        self.cancel_dial();
        // A pending claim, release or new tab can change the layout we're
        // about to save. Keep input suspended until the service responds.
        if matches!(self.panel, Some(Panel::Busy | Panel::Closing)) {
            self.present(Panel::Closing, window, cx);
            return false;
        }
        self.close_after_questions(window, cx)
    }

    pub(super) fn drafts(&self, cx: &gpui::App) -> usize {
        let pages = self.pages.iter();
        let drafts = pages.filter(|(_, c)| c.read(cx).conversation.has_draft(cx));
        drafts.count() + self.kept_drafts.len()
    }

    #[cfg(target_os = "macos")]
    pub(super) fn has_unsaved(&self, cx: &gpui::App) -> bool {
        // All windows go at once, so none keeps a document of another one.
        crate::views::editor_views(cx)
            .iter()
            .any(|view| view.read(cx).editor_protected(cx))
            || self.drafts(cx) > 0
            || self.commit_messages(self.items(), cx).is_some()
    }

    fn close_after_questions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some((_, active)) = self.active_page()
            && active.read(cx).composing(cx)
        {
            active.update(cx, |page, cx| page.status(crate::COMPOSING, cx));
            return false;
        }
        self.answered_window(window, cx, |tabs, w, cx| {
            if tabs.close_after_questions(w, cx) {
                w.remove_window();
            }
        }) && self.close_main_window(window, cx)
    }

    /// Whether only the end of some work gives the window back.
    pub(super) fn waiting(&self) -> bool {
        self.panel.as_ref().is_some_and(Panel::waits)
    }

    pub(super) fn finish_pending(
        &mut self,
        panel: Option<Panel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.panel, Some(Panel::Closing)) {
            self.panel = None;
            if self.check_window_close(window, cx) {
                window.remove_window();
            } else if self.panel.is_none() && self.dialog.is_none() {
                self.show(window, cx);
            }
        } else if let Some(panel) = panel {
            self.present(panel, window, cx);
        } else {
            self.show(window, cx);
        }
    }

    pub(super) fn session_route(&self, cx: &gpui::App) -> Route {
        self.active_page()
            .map(|(_, page)| page.read(cx).route.clone())
            .or_else(|| self.board_route(cx))
            .unwrap_or_else(|| self.primary.clone())
    }

    pub(super) fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Keep the list in a tab unless the terminal in front is on another computer.
        if self.tool_id(&self.session_item()).is_some()
            && let Some(sessions) = &self.sessions.view
            && self
                .active_page()
                .is_none_or(|(_, page)| page.read(cx).route == sessions.route)
        {
            return self.open_tool(self.session_item(), window, cx);
        }
        self.refresh_sessions(
            self.session_route(cx),
            None,
            self.panel.is_none(),
            window,
            cx,
        );
    }

    fn open_session(
        &mut self,
        resume: Option<(u64, Access)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.connect(resume, super::Placement::FromSessions, w, cx);
    }

    fn close_sessions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.swallow_held = true;
        if let Some(key) = self.tool_id(&self.session_item()) {
            self.request_close(Close::Pane(key), w, cx);
        } else {
            self.remove_sessions_view();
            self.show(w, cx);
        }
    }

    pub(super) fn focus_sessions(&self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.sessions.focus, cx);
        w.set_window_title(tr("GladTerm · Sessions"));
        cx.notify();
    }

    pub(super) fn sync_sessions(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.session_ids().collect();
        if ids.is_empty() {
            self.sessions.release();
        } else if self.sessions.view.is_some() {
            let preferred = self.session_pane();
            self.sessions.sync_pickers(&ids, preferred, cx);
            self.place_sessions(cx);
        } else if self.sessions_visible() {
            self.update_sessions(false, cx);
        }
    }

    /// Ask for current folders if the last list came without them.
    fn place_sessions(&mut self, cx: &mut Context<Self>) {
        if self.sessions_visible() && self.sessions.view.as_ref().is_some_and(|s| s.unplaced) {
            self.update_sessions(false, cx);
        }
    }

    fn session_refresh_allowed(&self, cx: &gpui::App) -> bool {
        // The confirmation refers to the displayed list, including its selected row.
        !matches!(
            self.panel,
            Some(Panel::ConfirmSessions(..) | Panel::Busy | Panel::Closing)
        ) && !self.sessions.composing(cx)
    }

    pub(super) fn update_sessions(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.sessions.load.is_some() || !self.session_refresh_allowed(cx) {
            return;
        }
        let route = self
            .sessions
            .view
            .as_ref()
            .map_or_else(|| self.session_route(cx), |s| s.route.clone());
        self.sessions.error = None;
        super::search_window::memory::prepare(cx);
        let target = route.clone();
        let folders = self.sessions_visible();
        // Ask once. A service that fails is asked again by the usual refresh.
        if folders && let Some(s) = &mut self.sessions.view {
            s.unplaced = false;
        }
        let job = cx.background_spawn(async move {
            if manual {
                target.ensure().await?;
            }
            wire::SessionList::shown(target.path(), folders).await
        });
        self.sessions.load = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |tabs, cx| {
                tabs.sessions.load = None;
                if !tabs.session_refresh_allowed(cx) {
                    // Nobody took these folders.
                    if folders && let Some(s) = &mut tabs.sessions.view {
                        s.unplaced = true;
                    }
                    return;
                }
                let result = result.map_err(|e| e.to_string()).and_then(|list| {
                    if manual {
                        tabs.prune_drafts(&route, &list);
                    }
                    // Who asks for the list wants to see where everything is.
                    let hold = (!manual || !folders).then_some(folders);
                    tabs.accept_session_list(route, list, hold, cx)?;
                    if manual && let Some(s) = &mut tabs.sessions.view {
                        s.error = None;
                    }
                    Ok(())
                });
                if let Err(error) = result {
                    tabs.sessions.fail(error);
                }
                // The list can have come into view since the request.
                tabs.place_sessions(cx);
                cx.notify();
            });
        }));
    }

    fn accept_session_list(
        &mut self,
        route: Route,
        mut list: wire::SessionList,
        // Whether the list has current folders, if rows must stay in place.
        hold: Option<bool>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.sessions.view.as_ref().is_none_or(|s| s.route != route) {
            self.new_sessions(route, list, None, cx)?;
            if let Some(s) = &mut self.sessions.view {
                s.unplaced = hold == Some(false);
            }
            return Ok(());
        }
        self.note_sessions(&route, &list, cx);
        self.resolve_states(&mut list, cx);
        let s = self.sessions.view.as_mut().unwrap();
        if list.instance != s.list.instance {
            return Err(
                tr("Session service changed. Detach the old tabs or open a new window.").to_owned(),
            );
        }
        if let Some(placed) = hold {
            hold_places(&s.list.entries, &mut list.entries, &mut s.moved);
            s.unplaced = !placed;
        } else {
            keep_places(&s.list.entries, &mut list.entries, &mut s.moved);
            s.unplaced = false;
        }
        s.picker.refresh(&s.list, &list);
        for picker in s.parked.values_mut() {
            picker.refresh(&s.list, &list);
        }
        s.list = list;
        Ok(())
    }

    /// Let sessions change their group once nobody is in the list. A question
    /// about the list keeps it as it was.
    pub(super) fn settle_sessions(&mut self, w: &Window, cx: &Context<Self>) {
        let waiting = |s: &Sessions| !s.moved.is_empty();
        if !self.sessions.view.as_ref().is_some_and(waiting) || !self.session_refresh_allowed(cx) {
            return;
        }
        let visible = self.visible_sessions();
        let s = self.sessions.view.as_mut().unwrap();
        let in_use = |id| s.picker_for(id).is_some_and(|picker| picker.in_use(w, cx));
        if visible.into_iter().any(in_use) {
            return;
        }
        for entry in &mut s.list.entries {
            if let Some(place) = s.moved.remove(&entry.id) {
                (entry.current, entry.project) = place;
            }
        }
        s.moved.clear();
        for picker in std::iter::once(&mut s.picker).chain(s.parked.values_mut()) {
            picker.moved(&s.list);
        }
    }

    pub(super) fn browse_route(
        &mut self,
        route: Route,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // An explicit connection from Hosts should return there on failure.
        self.refresh_sessions(route, None, false, window, cx);
    }

    fn refresh_sessions(
        &mut self,
        route: Route,
        error: Option<String>,
        in_view: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Leave the workspace interactive while a view reads its session list.
        self.sessions.load = None;
        super::search_window::memory::prepare(cx);
        if !in_view {
            self.present(Panel::Busy, window, cx);
        }
        let target = route.clone();
        let job = cx.background_spawn(async move {
            target.ensure().await?;
            wire::SessionList::shown(target.path(), true).await
        });
        let requester = self.sessions.active();
        // Nobody has seen the result of the last action yet.
        let reports = error.is_some();
        let load = cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if in_view {
                    this.sessions.load = None;
                    if this.panel.is_some() {
                        return;
                    }
                } else {
                    this.sessions.browse = None;
                    if matches!(this.panel, Some(Panel::Closing)) {
                        return this.finish_pending(None, w, cx);
                    }
                }
                let result = match result {
                    Ok(list) => {
                        this.prune_drafts(&route, &list);
                        if in_view && this.sessions.active() != requester {
                            // A different pane gained focus while the daemon was loading.
                            this.accept_session_list(route, list, None, cx)
                        } else {
                            this.new_sessions(route, list, error, cx)
                        }
                    }
                    Err(e) => {
                        if !in_view && let Some(h) = route.host() {
                            return this.host_failed(h, e, w, cx);
                        }
                        Err(e.to_string())
                    }
                };
                if let Err(reason) = result {
                    if !in_view {
                        return this.finish_pending(Some(Panel::Error(reason, true)), w, cx);
                    }
                    this.sessions.fail(reason);
                }
                if !in_view {
                    return this.open_tool(this.session_item(), w, cx);
                }
                if this.sessions.focus.is_focused(w) {
                    this.focus_sessions(w, cx);
                }
                cx.notify();
            });
        });
        if in_view {
            self.sessions.error = None;
            self.sessions.load = Some(load);
            if self.tool_id(&self.session_item()).is_some() {
                self.open_tool(self.session_item(), window, cx);
            } else {
                self.display_sessions();
                self.show(window, cx);
                window.focus(&self.sessions.focus, cx);
            }
        } else if reports {
            load.detach();
        } else {
            self.sessions.browse = Some(load);
        }
    }

    pub(super) fn new_sessions(
        &mut self,
        route: Route,
        mut list: wire::SessionList,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.note_sessions(&route, &list, cx);
        if self.pages.iter().any(|(_, page)| {
            let page = page.read(cx);
            page.route == route && page.view.instance != list.instance
        }) {
            return Err(
                tr("Session service changed. Detach the old tabs or open a new window.").to_owned(),
            );
        }
        let current = self
            .active_page()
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
        if let Some(s) = &mut self.sessions.view
            && s.route == route
            && s.list.instance == list.instance
        {
            keep_places(&s.list.entries, &mut list.entries, &mut s.moved);
        }
        // An explicit browse or finished batch starts a fresh selection only
        // in the invoking pane. Other panes keep their searches and marks.
        let picker = Box::new(Picker::new(
            &list,
            selected,
            self.sessions.focus.clone(),
            cx,
        ));
        if let Some(s) = &mut self.sessions.view
            && s.route == route
            && s.list.instance == list.instance
        {
            for other in s.parked.values_mut() {
                other.refresh(&s.list, &list);
            }
            s.list = list;
            s.unplaced = false;
            s.error = error;
            s.picker = picker;
        } else {
            self.sessions.view = Some(Sessions {
                active: None,
                picker,
                parked: Default::default(),
                route,
                list,
                error,
                moved: Default::default(),
                unplaced: false,
            });
            let ids: Vec<_> = self.session_ids().collect();
            let preferred = self.session_pane();
            self.sessions.sync_pickers(&ids, preferred, cx);
            self.sync_board(cx);
        }
        Ok(())
    }

    /// Tabs keep the names and folders of their sessions for questions and
    /// tooltips.
    pub(super) fn note_sessions(
        &self,
        route: &Route,
        list: &wire::SessionList,
        cx: &mut Context<Self>,
    ) {
        for (_, page) in &self.pages {
            let view = &page.read(cx).view;
            if page.read(cx).route != *route || view.instance != list.instance {
                continue;
            }
            let Some(entry) = list.index_of(view.id).map(|i| &list.entries[i]) else {
                continue;
            };
            page.update(cx, |page, _| {
                page.named.clone_from(&entry.name);
                if entry.current.is_some() {
                    page.place.clone_from(&entry.current);
                }
            });
        }
    }

    /// Ask the services of these panes once for names and current folders.
    pub(super) fn list_sessions(
        &self,
        keys: &HashSet<u64>,
        cx: &Context<Self>,
    ) -> Vec<gpui::Task<(Route, std::io::Result<wire::SessionList>)>> {
        let mut routes: Vec<Route> = Vec::new();
        for (_, page) in self.pages.iter().filter(|(key, _)| keys.contains(key)) {
            let page = page.read(cx);
            if !matches!(page.mode, crate::Mode::Disconnected) && !routes.contains(&page.route) {
                routes.push(page.route.clone());
            }
        }
        let ask = |route: Route| {
            cx.background_spawn(async move {
                let list = wire::SessionList::named(route.path()).await;
                (route, list)
            })
        };
        routes.into_iter().map(ask).collect()
    }

    /// The same for something that is already on screen.
    pub(super) fn learn_sessions(&self, keys: &HashSet<u64>, cx: &mut Context<Self>) {
        for job in self.list_sessions(keys, cx) {
            cx.spawn(async move |this, cx| {
                if let (route, Ok(list)) = job.await {
                    let _ = this.update(cx, |tabs, cx| {
                        tabs.note_sessions(&route, &list, cx);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    /// The tab and the row of a session.
    fn known_session<'a>(
        &'a self,
        instance: &str,
        id: u64,
        cx: &'a gpui::App,
    ) -> (Option<&'a Client>, Option<&'a wire::Entry>) {
        let mut pages = self.pages.iter().map(|(_, page)| page.read(cx));
        let page = pages.find(|page| page.view.id == id && page.view.instance == instance);
        let list = self.sessions.view.as_ref().map(|s| &s.list);
        let entry = list
            .filter(|list| list.instance == instance)
            .and_then(|list| Some(&list.entries[list.index_of(id)?]));
        (page, entry)
    }

    /// The user can change a name later. The stored one counts only when neither a
    /// tab nor the list has the session.
    pub(super) fn with_name(&self, about: &About, cx: &gpui::App) -> About {
        let mut about = about.clone();
        match self.known_session(&about.instance, about.number, cx) {
            (_, Some(entry)) => about.name.clone_from(&entry.name),
            (Some(page), None) => about.name.clone_from(&page.named),
            (None, None) => {}
        }
        about
    }

    /// Add what a tab or the list knows about a session.
    pub(super) fn describe(&self, instance: &str, about: &mut About, cx: &gpui::App) {
        about.instance = instance.into();
        *about = self.with_name(about, cx);
        let (page, entry) = self.known_session(instance, about.number, cx);
        if about.mark == Mark::Terminal
            && let Some(page) = page
        {
            let agent = page.terminal_agent();
            let chat = page.chat.as_ref().map(|chat| &chat.harness);
            about.mark = Mark::of(agent.as_deref(), chat.map(|harness| &harness.detector));
            if let Some(name) = page.agent_name() {
                about.program = name;
            }
        }
        about.path = page
            .and_then(|page| page.place.clone())
            .or_else(|| entry?.folder().cloned())
            .or(about.path.take())
            .or_else(|| page?.shown_folder());
    }

    // A replaced service reuses session numbers at the same path.
    pub(super) fn session_index(
        &self,
        route: &Route,
        instance: &str,
        id: u64,
        cx: &Context<Self>,
    ) -> Option<usize> {
        self.pages.iter().position(|(_, page)| {
            let page = page.read(cx);
            &page.route == route && page.view.id == id && page.view.instance == instance
        })
    }

    fn choose(&mut self, index: usize, watch: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.sessions.view
        else {
            return;
        };
        if picker.composing(cx) {
            return;
        }
        let entry = &list.entries[index];
        let id = entry.id;
        if let Some(i) = self.session_index(route, &list.instance, id, cx) {
            self.select_view(self.pages[i].0, window, cx);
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
        }) = &self.sessions.view
        else {
            return;
        };
        if picker.composing(cx) {
            return;
        }
        let entry = &list.entries[index];
        if !self.can_end(
            self.session_index(route, &list.instance, entry.id, cx),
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
        if matches!(self.panel, Some(Panel::Unsaved(_))) {
            return self.edits_key(key, window, cx);
        }
        if matches!(
            self.panel,
            Some(
                Panel::ChooseClose(_)
                    | Panel::EndTab(_)
                    | Panel::Detach(_)
                    | Panel::DiscardWindow(_)
            )
        ) && !key.is_held
            && self.keys.pressed(key) == Some(gladterm_control::Action::Sessions)
        {
            cx.stop_propagation();
            return self.review_sessions(window, cx);
        }
        if matches!(self.panel, Some(Panel::ChooseClose(_))) {
            return self.close_choice_key(key, window, cx);
        }
        if matches!(self.panel, Some(Panel::Titles(_))) {
            return self.title_key(key, window, cx);
        }
        if window.is_window_active() && self.panel.as_ref().is_some_and(Panel::has_buttons) {
            let k = &key.keystroke;
            let plain = k.modifiers == gpui::Modifiers::default();
            let back = k.key == "tab" && k.modifiers == gpui::Modifiers::shift();
            match k.key.as_str() {
                // GPUI presses the focused button.
                "enter" | "space"
                    if plain && !key.is_held && !self.panel_focus.is_focused(window) =>
                {
                    return;
                }
                "tab" | "left" | "right" | "up" | "down" if plain || back => {
                    step(back || matches!(k.key.as_str(), "left" | "up"), window, cx);
                }
                _ => {}
            }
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
        if key != "escape" {
            return;
        }
        let wait = match self.panel {
            Some(Panel::Busy) => self.cancel_dial() || self.sessions.browse.take().is_none(),
            Some(Panel::Closing) => true,
            _ => false,
        };
        if !wait {
            self.dismiss_panel(window, cx)
        }
    }

    pub(super) fn render_panel(&self, panel: &Panel, cx: &mut Context<Self>) -> Stateful<Div> {
        let ui = crate::theme::Theme::get(cx).ui();
        let root = div()
            .id("panel")
            .role(Role::Dialog)
            .aria_label(panel.title())
            .modal()
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.panel_focus)
            // A click can reach the last frame of a panel that is gone. It must
            // not take the keyboard from the view that has it now.
            .on_any_mouse_down(cx.listener(|tabs, _, w, _| {
                if tabs.panel.is_none() {
                    w.prevent_default();
                }
            }))
            .capture_key_down(cx.listener(Self::panel_key));
        if self.panel_delay.is_some() {
            return root;
        }
        let root = root
            .bg(gpui::rgba(0x050c184d))
            .flex()
            .items_center()
            .justify_center()
            .px_5()
            .py(px(crate::BAR))
            .font(crate::fonts::Face::Interface.current(cx))
            .text_size(crate::theme::ui_text(cx))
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
        let heading = |text: SharedString| {
            div()
                .flex_1()
                .text_size(crate::theme::ui_text(cx))
                .font_weight(FontWeight::SEMIBOLD)
                .child(crate::speech::text(text))
        };
        let button = |label| super::picker::button(ui, label);
        let titled = |text| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(heading(text))
                .child(Self::panel_close(cx))
        };
        let title = |label: &'static str| titled(tr(label).into());
        let actions = || div().flex().justify_end().items_center().gap_3();
        let content = match panel {
            Panel::ViewError(e) => card.child(title("View unavailable").flex_none()).child(
                div()
                    .id("view-error")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(crate::speech::text(tr(e).to_owned())),
            ),
            Panel::Titles(t) => self.render_titles(t, card, cx),
            Panel::Busy => card
                .w(gpui::auto())
                .child(crate::speech::news(tr("Connecting…"))),
            Panel::Closing => card
                .w(gpui::auto())
                .child(crate::speech::news(tr("Finishing up before closing…"))),
            Panel::SaveFailed(e) => card
                .child(title("Could not save this window"))
                .child(crate::speech::news(tr(e).to_owned()))
                .child(crate::speech::text(tr(
                    "Check your state directory permissions and available space.",
                )))
                .child(
                    actions().child(stop(button("Close without saving"), cx).on_click(
                        cx.listener(|this, _, w, cx| {
                            if !this.search_saving(cx)
                                && this.window_answered(w, cx)
                                && !this.stop_transfer(w, cx)
                            {
                                w.remove_window();
                            }
                        }),
                    )),
                ),
            Panel::Error(e, socket) => card
                .child(title("Could not connect"))
                .child(crate::speech::news(tr(e).to_owned()))
                .when(*socket, |card| {
                    card.child(crate::speech::text(tr(
                        "Check the socket and start ./gladterm serve if needed.",
                    )))
                })
                .child(
                    actions().child(
                        first_stop(button("Retry list"), &self.panel_first, cx)
                            .on_click(cx.listener(|this, _, w, cx| this.browse(w, cx))),
                    ),
                ),
            Panel::Refused(what, reason) => card
                .child(titled(what.clone().into()))
                .child(crate::speech::news(tr(reason).to_owned())),
            Panel::CheckingClose { .. } => {
                card.child(title("Checking the foreground application…"))
            }
            Panel::ChooseClose(choice) => self.render_close_choice(choice, card, cx),
            Panel::Unsaved(prompt) => self.render_unsaved(prompt, card, cx),
            Panel::EndTab(keys) => self.render_end_tab(keys, card, cx),
            Panel::Detach(_) | Panel::DiscardWindow(_) => self.render_detach(panel, card, cx),
            Panel::ConfirmSessions(kind, _) => {
                let Sessions {
                    route,
                    list,
                    picker,
                    ..
                } = self.sessions.view.as_ref().unwrap();
                let (prompt, action, summary, message, warning) = match kind {
                    Confirm::End(selected) => {
                        let entry = &list.entries[*selected];
                        let draft = self.kept_draft(&list.instance, entry.id)
                            || self
                                .session_index(route, &list.instance, entry.id, cx)
                                .is_some_and(|t| {
                                    self.pages[t].1.read(cx).conversation.has_draft(cx)
                                });
                        let (prompt, message, action) = if entry.exit.is_some() {
                            (
                                "Remove finished session?",
                                "This deletes the finished session and its terminal history for everyone.",
                                "Remove session",
                            )
                        } else {
                            (
                                "End session?",
                                "This stops the program and deletes its terminal history for everyone. Unsaved work may be lost.",
                                "End session",
                            )
                        };
                        (
                            prompt,
                            action,
                            sessions::summary(entry),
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
                let host = self.host_label(route);
                card.gap_3()
                    .py_3()
                    .child(title(prompt).flex_none())
                    .child(
                        div()
                            .flex()
                            // A long name moves the computer to the next line.
                            .flex_wrap()
                            .flex_none()
                            .items_center()
                            .gap_2()
                            .text_color(rgb(ui.link))
                            .child(div().min_w_0().child(crate::speech::text(summary)))
                            .child(
                                div()
                                    .id("session-host")
                                    .min_w(crate::theme::ui_text(cx) * 8.)
                                    .flex_1()
                                    .truncate()
                                    .tooltip(super::toolbar::tip(host.clone()))
                                    .child(host),
                            ),
                    )
                    .child(
                        div()
                            .id("session-details")
                            .min_h_0()
                            .overflow_y_scroll()
                            .text_size(crate::theme::ui_text(cx))
                            .line_height(px(20.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(div().flex_none().child(crate::speech::text(message)))
                            .when_some(warning, |body, warning| {
                                body.child(
                                    div()
                                        .flex_none()
                                        .text_color(rgb(ui.warning))
                                        .child(crate::speech::text(warning)),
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
                                    .text_size(crate::theme::ui_text(cx))
                                    .text_color(rgb(ui.muted))
                                    .child(crate::speech::text(tr("Y   Confirm     Esc   Cancel"))),
                            )
                            .child(
                                first_stop(button("Cancel"), &self.panel_first, cx).on_click(
                                    cx.listener(|this, _, w, cx| this.cancel_confirmation(w, cx)),
                                ),
                            )
                            .child(
                                stop(crate::button::button("confirm-sessions", tr(action)), cx)
                                    .rounded_md()
                                    .py_1()
                                    .px_3()
                                    .map(|s| {
                                        if matches!(kind, Confirm::Attach(_)) {
                                            s.bg(rgb(ui.accent))
                                                .text_color(rgb(ui.on_accent))
                                                .hover(|s| s.bg(rgb(ui.accent_hover)))
                                        } else {
                                            s.bg(rgb(ui.danger))
                                                .text_color(rgb(ui.error))
                                                .hover(|s| s.bg(rgb(ui.danger_hover)))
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
        self.panel_motion.wrap(root, content, cx)
    }

    fn host_label(&self, route: &Route) -> String {
        match route.host() {
            Some(host) => format!("SSH  {}", host.target),
            None if self.launchers.is_some() => tr("This computer").to_owned(),
            None => route.path().to_owned(),
        }
    }

    /// Say so when the list belongs to another computer than the terminal in
    /// front. Both can have a session of the same number.
    fn other_computer(&self, route: &Route, cx: &Context<Self>) -> Option<Div> {
        let (_, page) = self.active_page()?;
        let front = &page.read(cx).route;
        if front == route {
            return None;
        }
        let ui = crate::theme::Theme::get(cx).ui();
        let name = |route: &Route| match route.host() {
            Some(host) => host.target.clone(),
            None => self.host_label(route),
        };
        let show = msg("Show {}", &[&name(front)]);
        let line = msg("Sessions on {}", &[&name(route)]);
        Some(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id("other-computer")
                        .spoken(line.clone())
                        .flex_auto()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(ui.warning))
                        .tooltip(super::toolbar::tip(line.clone()))
                        .child(line),
                )
                .child(
                    super::picker::control(ui, "show-front-sessions", show.clone())
                        .min_w_0()
                        .px_2()
                        .text_color(rgb(ui.link))
                        .tooltip(super::toolbar::tip(show.clone()))
                        .child(div().truncate().child(show))
                        .on_click(cx.listener(|this, _, w, cx| this.browse(w, cx))),
                ),
        )
    }

    pub(super) fn render_sessions(
        &self,
        id: u64,
        rect: super::layout::Rect,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        use super::toolbar::tip;
        let ui = crate::theme::Theme::get(cx).ui();
        let text = f32::from(crate::theme::pane_text(cx));
        // Reserve room for the checkbox, row actions and a legible name.
        let narrow = rect.w < 110. + 13. * text;
        // The keys stand beside two buttons. Cut off they would help nobody.
        let keys = rect.w >= 110. + 19. * text;
        let short = rect.h < 310. + 4. * text
            && self
                .sessions
                .view
                .as_ref()
                .is_some_and(|s| !s.list.entries.is_empty());
        let pane = self
            .sessions
            .view
            .as_ref()
            .and_then(|s| s.picker_for(id).map(|p| (s, p)));
        let focus = pane.map(|(_, picker)| &picker.focus).or_else(|| {
            (self.session_item() == Item::Sessions(id)).then_some(&self.sessions.focus)
        });
        let card = div()
            .id(("sessions", id))
            .role(Role::Group)
            .aria_label(tr("Sessions"))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .size_full()
            .overflow_hidden()
            .px_2()
            .text_size(crate::theme::pane_text(cx))
            .line_height(px(19.))
            .when_some(focus, |card, focus| card.track_focus(focus))
            .capture_key_down(cx.listener(move |t, key: &KeyDownEvent, w, cx| {
                if t.sessions
                    .view
                    .as_ref()
                    .is_some_and(|s| s.active != Some(id))
                {
                    t.touch_tool(&Item::Sessions(id));
                    t.sessions.activate(id, cx);
                }
                if t.sessions.view.is_some() {
                    t.session_key(key, short, w, cx);
                } else if key.keystroke.key == "escape" {
                    t.close_sessions(w, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|t, _, w, cx| {
                    if !t.sessions.focus.contains_focused(w, cx) {
                        t.focus_sessions(w, cx);
                    }
                }),
            );
        let Some((
            Sessions {
                route, list, error, ..
            },
            picker,
        )) = pane
        else {
            if let Some(err) = &self.sessions.error {
                return card.child(crate::speech::news(err.clone())).child(
                    crate::button::button("retry-sessions", tr("Retry list"))
                        .text_color(rgb(ui.link))
                        .child(tr("Retry list"))
                        .on_click(cx.listener(|t, _, w, cx| t.browse(w, cx))),
                );
            }
            return card.child(crate::speech::text(tr("Connecting…")));
        };
        let mut card = card.py_2().gap_1();
        // Keep search and the session list reachable when the dock is split
        // vertically. The chevron reveals the other controls on demand.
        if short {
            card = card
                .children(self.other_computer(route, cx))
                .child(picker.search_row(true, cx));
            if let Some(options) = picker.options(list, cx) {
                return card.child(options);
            }
            if !picker.expanded {
                return card
                    .when_some(route.host(), |d, host| {
                        d.child(
                            div()
                                .truncate()
                                .text_color(rgb(ui.link))
                                .child(crate::speech::text(format!("SSH    {}", host.target))),
                        )
                    })
                    .when_some(error.as_ref(), |d, text| {
                        d.child(
                            div()
                                .text_color(rgb(ui.error))
                                .child(crate::speech::news(text.clone())),
                        )
                    })
                    .child(self.session_rows(route, list, picker, narrow, cx));
            }
        }
        let tool = |label, icon: Div| {
            super::picker::control(ui, label, tr(label))
                .flex()
                .items_center()
                .justify_center()
                .min_h(px(27.))
                .gap_1()
                .px_2()
                .child(icon)
        };
        let button = |label, icon: Div| {
            if narrow {
                return tool(label, icon);
            }
            super::picker::control(ui, label, tr(label))
                .min_w_0()
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .child(div().min_w_0().truncate().child(tr(label)))
        };
        let actions = || {
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .items_center()
                .gap_1()
        };
        let controls = div()
                // A press ends on the computer that was shown when it began.
                .id(format!("session-controls-{}", list.instance))
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap_1()
                .when(short, |s| s.overflow_y_scroll())
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .child(tool("Refresh", crate::icon!("rotate-cw", 15.))
                            .tooltip(tip(format!("{}    F5", tr("Refresh"))))
                            .on_click(cx.listener(|t,_,_,cx| t.update_sessions(true,cx))))
                        .when(route.host().is_none(), |row| {
                            let host = self.host_label(route);
                            row.child(
                                tool("Hosts", crate::icon!("monitor", 15.))
                                    .aria_description(host.clone())
                                    .text_color(rgb(ui.link))
                                    .tooltip(tip(format!("{host}  ·  {}", tr("Hosts"))))
                                    .on_click(cx.listener(|this, _, w, cx| this.open_settings(gladterm_control::Action::Hosts, w, cx))),
                            )
                        })
                        .child(div().flex_1())
                        .when_some(self.access_target(route,list,cx), |row, current| {
                            let id = current.view.id;
                            let instance = current.view.instance.clone();
                            let watching = current.view.watching();
                            let (action, hint, icon) = if watching {
                                ("Take control", "", crate::icon!("key", 15.))
                            } else {
                                (
                                    "Release",
                                    tr("Let another window or device control this session. This one keeps watching."),
                                    crate::icon!("eye", 15.),
                                )
                            };
                            let entry = &list.entries[list.index_of(id).unwrap()];
                            let title = format!("{} · {}    A", tr(action), entry_name(entry));
                            // A press ends on the session that was active when it began.
                            row.child(div().id(format!("session-access-{id}")).child(
                                tool(action, icon)
                                    .text_color(rgb(ui.warning))
                                    .tooltip(tip(format!("{title}\n{hint}").trim_end().to_owned()))
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        let same = this.active_page().is_some_and(|(_, client)| {
                                            let view = &client.read(cx).view;
                                            view.id == id
                                                && view.instance == instance
                                                && view.watching() == watching
                                        });
                                        if same {
                                            this.change_access(w, cx);
                                        }
                                    })),
                            ))
                        })
                        .child(
                            tool("New shell", crate::icon!("plus", 15.))
                                .tooltip(tip(tr("New shell")))
                                .text_color(rgb(ui.link))
                                .on_click(cx.listener(|this, _, w, cx| this.open_session(None, w, cx))),
                        ),
                )
                .children((!short).then(|| self.other_computer(route, cx)).flatten())
                .when_some(route.host(), |card, host| {
                    card.child(div().flex().flex_none().items_center().gap_3()
                        .child(div().flex_1().truncate().text_color(rgb(ui.link)).child(crate::speech::text(format!("SSH    {}", host.target))))
                        .child(tool("Hosts", crate::icon!("monitor", 15.)).tooltip(tip(tr("Hosts"))).on_click(cx.listener(|this, _, w, cx| this.open_settings(gladterm_control::Action::Hosts, w, cx)))))
                })
                .when_some(error.as_ref(), |card, text| {
                    card.child(div().text_color(rgb(ui.error)).child(crate::speech::news(text.clone())))
                })
                .when(list.entries.is_empty(), |s| {
                    s.child(crate::speech::text(tr("No sessions yet. Choose New shell to start one.")))
                })
                .when(!short && !list.entries.is_empty(), |s| {
                    s.child(picker.search_row(false, cx))
                        .child(picker.filters_row(cx))
                        .children(picker.options(list, cx))
                        .child(self.session_rows(route, list, picker, narrow, cx))
                })
                .map(|card| if list.entries.is_empty() {
                    card.child(div().text_size(crate::theme::pane_text(cx)).text_color(rgb(ui.muted)).child(crate::speech::text(tr("Ctrl+Shift+T   New shell"))))
                } else {
                    if picker.marked.as_ref().is_some_and(|marked| marked.is_empty()) {
                        return card.child(actions().flex_none().text_size(crate::theme::pane_text(cx))
                            .child(crate::speech::text(msg("{} selected", &[&0])))
                            .child(button("Clear", crate::icon!("x", 15.)).tooltip(tip(tr("Clear"))).on_click(cx.listener(|tabs, _, w, cx| {
                                if let Some(s) = &mut tabs.sessions.view {
                                    s.picker.marked = None;
                                    tabs.focus_sessions(w, cx);
                                }
                            }))));
                    }
                    let available = self.available(route,list,picker,cx);
                    let selected = picker.marked.as_ref().map_or(0, |marked| marked.len());
                    let end = available.end.len();
                    let attach = available.attach.len();
                    let hint = "Up/Down   Choose     Enter   Open     W   Watch     F5   Refresh     Esc   Back";
                    card.child(actions().flex_none().text_size(crate::theme::pane_text(cx))
                        .when(keys || picker.marked.is_some(), |row| row.child(div().id("session-keys").flex_1().min_w_0().truncate()
                            .text_color(rgb(ui.muted)).tooltip(tip(tr(hint)))
                            .child(if picker.marked.is_none() {
                                format!("W {}  F5 {}",tr("Watch"),tr("Refresh"))
                            } else if available.count==selected {
                                msg("{} selected",&[&available.count])
                            } else {
                                msg("{} selected · {} hidden",&[&available.count,&(selected-available.count)])
                            })))
                        .child(button(picker.attach_label(), crate::icon!("corner-down-left", 15.))
                            .whitespace_nowrap()
                            .child(format!("({attach})")).aria_description(attach.to_string())
                            .tooltip(tip(format!("{} · {}",tr(picker.attach_label()), tr("Alt+A   Open detached running sessions in new tabs."))))
                            .when(attach == 0, |s| crate::button::disabled(s).text_color(rgb(ui.muted)))
                            .when(attach > 0, |s| s.text_color(rgb(ui.link)).on_click(cx.listener(|tabs, _, w, cx| tabs.request_batch(Batch::Attach, w, cx)))))
                        .child(button(picker.end_label(), crate::icon!("square", 15.))
                            .whitespace_nowrap()
                            .child(format!("({end})")).aria_description(end.to_string())
                            .tooltip(tip(format!("{} · {}",tr(picker.end_label()), tr("Alt+Delete   Skip local drafts, read-only tabs and sessions controlled elsewhere."))))
                            .when(end == 0, |s| crate::button::disabled(s).text_color(rgb(ui.muted)))
                            .when(end > 0, |s| s.text_color(rgb(ui.error)).on_click(cx.listener(|tabs, _, w, cx| tabs.request_batch(Batch::EndAll, w, cx))))))
                });
        if short {
            // Keep the bulk actions above the wrapping filters in short panes.
            card.child(crate::scrollbar::Panel(
                controls.child(picker.filters_row(cx)),
            ))
        } else {
            card.child(controls)
        }
    }
}

#[test]
fn rows_in_use_keep_their_place_until_nobody_is_in_the_list() {
    let list = |place: Option<(&str, &str)>| {
        let row = |id: u64| wire::Entry {
            state: crate::overview::State::Running,
            id,
            name: None,
            workspace: None,
            directory: Some("/start".into()),
            current: place.map(|(folder, _)| folder.into()),
            project: place.map(|(_, project)| project.into()),
            program: None,
            agent: None,
            pid: 1,
            exit: None,
            controlled: false,
        };
        vec![row(1), row(2)]
    };
    let (shop, web) = (Some(("/shop/src", "/shop")), Some(("/web", "/web")));
    let mut moved = HashMap::new();
    let mut shown = list(shop);
    let mut refresh = |new: Vec<wire::Entry>, moved: &mut _| {
        let mut new = new;
        hold_places(&shown, &mut new, moved);
        shown = new;
        assert_eq!(shown[0].project().unwrap(), "/shop");
    };
    refresh(list(web), &mut moved);
    assert_eq!(moved[&1].1.as_deref(), Some("/web"));
    // A list without places does not forget where the session went.
    refresh(list(None), &mut moved);
    assert_eq!(moved.len(), 2);
    // An explicit refresh moves the rows. The programs have ended since.
    let mut ended = list(None);
    keep_places(&list(shop), &mut ended, &mut moved.clone());
    assert_eq!(ended[0].project().unwrap(), "/web");
    keep_places(&list(shop), &mut ended, &mut HashMap::new());
    assert_eq!(ended[0].project().unwrap(), "/web");
    let mut ended = list(None);
    keep_places(&list(shop), &mut ended, &mut HashMap::new());
    assert_eq!(ended[0].folder().unwrap(), "/shop/src");
    // It went back.
    refresh(list(shop), &mut moved);
    assert!(moved.is_empty());
}
