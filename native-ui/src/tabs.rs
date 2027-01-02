//! One keyboard target, independent visible PTYs, and window-wide docks.
mod again;
mod bars;
mod board;
mod child_window;
pub(crate) mod dialog;
pub(crate) mod input_menu;
pub(crate) use bars::swallow_held;
pub(crate) use board::status as activity_badge;
mod close;
mod commands;
mod control;
mod cross_window;
mod docks;
pub(crate) mod launcher;
pub(super) mod layout;
mod notice;
mod notifications;
mod palette;
mod pane_drag;
pub(crate) use pane_drag::draggable;
mod placement;
mod preferences;
mod preview;
pub(crate) use preferences::{Families, Spectrum, Track};
mod program_notices;
mod program_watch;
pub(crate) use program_watch::ProgramWatch;
mod project;
mod reload;
mod restart;
mod scroll_shot;
mod search_window;
mod session_end;
mod session_line;
mod settings_window;
mod surface;
mod terminal_picture;
mod titles;
mod toolbar;
pub(crate) use toolbar::edge_width;
mod tools;
mod unsaved;
mod updates;
mod welcome;
use super::chat::Harness;
use super::platform::transcript;
use board::{MessagePlace, SessionPlace};
use docks::Docks;
use gladterm_control::commands::tab::TabColor;
use layout::{Axis, Group};
use std::{path::PathBuf, rc::Rc};
use surface::{Drag, Geometry};
pub(crate) use titles::{session_name, session_title};
pub(crate) use toolbar::{menu_tip, path_end, plugin_tip, tip};
mod find;
#[cfg(test)]
pub(crate) use find::Hit;
pub(crate) use find::Hits;
mod panel;
mod picker;
mod remote;
mod resume;
#[path = "window_events.rs"]
mod window_events;
mod windows;
mod workspace;
use super::{Access, ChatView, Client, Grid, Mode, grid, plugins, wire};
use crate::i18n::{msg, tr};
use gpui::{App, Context, Entity, EventEmitter, ScrollHandle, Window, prelude::*};
use panel::Panel;
pub(crate) use reload::watch_settings;
pub(super) use remote::Route;
pub(crate) use restart::Handover;
pub(crate) use resume::Memory;
pub(crate) use terminal_picture::{PictureSource, PictureUse};
pub(crate) use workspace::SavedWindow;

#[derive(Clone)]
pub enum Action {
    Run(gladterm_control::Action),
    ForegroundAcp,
    ConnectionLog(u64),
    OpenLocation(PathBuf, usize, usize),
    OpenPicture(PathBuf),
    /// A picture that was checked, or whose reason not to show Editor tells.
    ShowPicture(PathBuf),
    /// A video that the user pressed in Chat, and when.
    PlayVideo(PathBuf, std::time::Instant),
    /// A picture of the terminal or of Chat from its menu.
    UsePicture(PictureSource, PictureUse),
    ChatPath(PathBuf, usize, usize),
    ChatArchive(PathBuf),
    Launch(Option<String>, Option<(Axis, bool)>),
    /// Go to the session of an alert in the list of notifications.
    Visit(SessionPlace),
    /// Go where a message leads, which can have left the list.
    OpenMessage(u64, MessagePlace),
    /// Turn off a plugin, or all of them.
    PluginOff(Option<String>),
    ZoomPane,
    Capture(gpui::EntityId),
    Open,
    Access,
    NewWindow(Option<String>),
    RenameTab(usize),
    MoveTab(usize, usize),
    ColorTab(usize, TabColor),
    DuplicateTab(usize),
    Reconnect,
    Select(u64),
    Pin(u64, docks::Side),
    Unpin(docks::Side),
    MoveDock(docks::Side, docks::Side),
    Close(Close),
    /// A place in a file on the host of an SSH terminal.
    HostLocation(crate::views::host::Location),
}

#[derive(Clone, Copy)]
pub enum Close {
    Detach(u64),
    Pane(u64),
    Tab(usize),
    EndTab(usize),
    Others(usize),
    Right(usize),
}

impl EventEmitter<Action> for Client {}

/// A terminal that a command opens. The default is the user's shell.
#[derive(Default)]
struct Quiet {
    /// The host, folder and service to use. Without it, those of a new tab.
    origin: Option<LaunchOrigin>,
    /// The name of a launcher entry, such as `claude` or `opencode`.
    agent: Option<String>,
    /// That entry as the caller resolved it, so that no later change counts.
    entry: Option<(String, crate::agents::Agent)>,
    /// The path of a Chat adapter instead of a launcher entry.
    adapter: Option<String>,
    argv: Vec<String>,
    /// Without it, the folder of the origin.
    cwd: Option<String>,
    /// Attach this session instead of starting a program.
    attach: Option<(u64, Access)>,
    /// Columns and rows. Without it, those of the whole window.
    dims: Option<(usize, usize)>,
}

/// What to start or attach, independent of where its pane goes.
struct Start {
    route: Route,
    instance: Option<String>,
    parent: Option<u64>,
    /// Attach this session instead of starting a program.
    resume: Option<(u64, Access)>,
    /// A launcher entry such as `claude`, `acp:opencode` or `tui:opencode`.
    reader: Option<String>,
    /// What that entry runs, if it was read before. Else it is read now.
    entry: Option<crate::agents::Agent>,
    /// Without it and without a reader, the user's shell. A reader passes it on
    /// to its program.
    argv: Vec<String>,
    cwd: Option<String>,
    dims: Option<(usize, usize)>,
}

#[derive(Clone)]
struct LaunchOrigin {
    route: Route,
    instance: Option<String>,
    parent: Option<u64>,
}

#[derive(Clone)]
enum Placement {
    First(String),
    FromSessions,
    Tab,
    Chat(String),
    ChatSplit(String, Axis, bool),
    Split(Axis, bool),
}

impl Placement {
    fn chat(action: gladterm_control::Action) -> Option<Self> {
        Self::reader(action).map(|id| Self::Chat(id.into()))
    }

    fn agent(&self) -> Option<&str> {
        match self {
            Self::Chat(reader) | Self::ChatSplit(reader, ..) => Some(reader),
            _ => None,
        }
    }

    fn reader(action: gladterm_control::Action) -> Option<&'static str> {
        if action == gladterm_control::Action::OpenCode {
            return Some(launcher::acp::OPENCODE.reader);
        }
        Harness::from_action(action).map(Harness::program)
    }
}

#[derive(Default)]
pub struct Settings {
    pub rich: bool,
    pub metrics: grid::Metrics,
}

pub struct Tabs {
    logo: welcome::Logo,
    wordmark: welcome::Logo,
    launchers: Option<PathBuf>,
    primary: Route,
    temporary: bool,
    /// Nothing is open here, not even a dock.
    vacant: bool,
    /// Panes came from another window, and this one has not drawn them yet.
    arriving: bool,
    /// Whether the window has drawn once. Nothing watches the service before.
    drawn: bool,
    /// Whether this is the active window.
    focused: bool,
    // Empty windows still belong to the service that owned their panes.
    primary_instance: Option<String>,
    // At most one draft per local session. Never part of a saved workspace.
    kept_drafts: std::collections::HashMap<u64, close::KeptDraft>,
    /// The unsaved work that the user gave up in the questions of this close.
    agreed: Vec<unsaved::Work>,
    /// The same when the session was about to end, but the window stayed.
    #[cfg(any(target_os = "macos", windows))]
    given_up: unsaved::GivenUp,
    /// The window closes because the person quits GladTerm.
    quitting: bool,
    closed: again::ClosedTabs,
    control: Option<control::Listener>,
    changes: control::Changes,
    layout_queue: control::Queue,
    questions: control::Questions,
    window_title: Option<String>,
    events: Option<Box<window_events::Events>>,
    // Layout keys belong to this window. PTY numbers belong to a daemon.
    next_key: u64,
    pages: Vec<(u64, Entity<Client>)>,
    tools: std::collections::HashMap<u64, docks::Item>,
    // A tool can own focus even when other panes contain live terminals.
    current: Option<usize>,
    last_terminal: Option<u64>,
    groups: Vec<Group>,
    group: usize,
    last_tab: Option<u64>,
    keys: Rc<palette::Bindings>,
    docks: Docks,
    /// The keyboard is on the buttons of a bar.
    walk: Option<bars::Walk>,
    /// The bars used the last key, or it left a pane. While it is held, its
    /// repeats must not reach a program.
    pub(crate) swallow_held: bool,
    incoming: Option<docks::Incoming>,
    board: Option<board::Board>,
    /// The path and alerts of the other services that this window watched before.
    feeds: std::collections::HashMap<String, (String, board::Activity)>,
    messages: board::Messages,
    program_notices: program_notices::ProgramNotices,
    geometry: Geometry,
    // Temporary view of one leaf. Never mutate the saved split tree to zoom.
    zoomed: Option<u64>,
    drag: Option<Drag>,
    title_drag: crate::platform::window::TitleDrag,
    scroll: ScrollHandle,
    launcher: launcher::Launcher,
    tools_button: preview::Button,
    bell: preview::Button,
    /// One dialog from the desktop, or one export, at a time.
    capturing: bool,
    notice: Option<notice::Notice>,
    input_menu: Option<Box<input_menu::InputMenu>>,
    view_menu: Option<toolbar::ViewMenu>,
    sessions: panel::SessionState,
    /// The hosts of running `gladterm host` commands. They keep a connection.
    host_work: Vec<std::rc::Weak<str>>,
    panel: Option<Panel>,
    panel_motion: dialog::Motion,
    /// Runs while a short wait does not show yet.
    panel_delay: Option<gpui::Task<()>>,
    dialog: Option<gpui::Entity<dialog::Dialog>>,
    panel_focus: gpui::FocusHandle,
    /// Takes no text. The keyboard waits here after the tab of an open dialog or
    /// menu closed, so that the rest of the typing reaches no program.
    nowhere: gpui::FocusHandle,
    /// The button of a panel that has the keyboard first.
    panel_first: gpui::FocusHandle,
    /// The dock that had the keyboard before the panel.
    panel_return: Option<gpui::FocusHandle>,
    scroll_shot: Option<scroll_shot::ScrollShot>,
    search: search_window::Link,
    resume: resume::Resume,
}

impl Tabs {
    pub fn new(
        path: String,
        project: PathBuf,
        first: Option<wire::Session>,
        saved: std::io::Result<Option<SavedWindow>>,
        temporary: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut tabs = Self::blank(Route::Primary(path), project, temporary, window, cx);
        match first {
            Some(session) => {
                if temporary && cx.global::<crate::theme::Preferences>().default_sidebar {
                    tabs.default_sidebar();
                }
                tabs.add(
                    tabs.primary.clone(),
                    session,
                    Settings {
                        rich: false,
                        metrics: grid::Metrics::configured(cx, None),
                    },
                    Placement::Tab,
                    window,
                    cx,
                );
                tabs.start_window_script(cx);
            }
            None => tabs.reopen(saved, window, cx),
        }
        tabs
    }

    fn blank(
        primary: Route,
        project: PathBuf,
        temporary: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut tabs = Self {
            logo: Default::default(),
            wordmark: Default::default(),
            launchers: std::env::var_os("GLADTERM_LAUNCHERS").map(PathBuf::from),
            primary,
            temporary,
            vacant: true,
            arriving: false,
            drawn: false,
            focused: false,
            primary_instance: None,
            kept_drafts: Default::default(),
            agreed: Vec::new(),
            #[cfg(any(target_os = "macos", windows))]
            given_up: Default::default(),
            quitting: false,
            closed: Default::default(),
            control: None,
            changes: Default::default(),
            layout_queue: Default::default(),
            questions: Default::default(),
            window_title: None,
            events: None,
            next_key: 0,
            pages: vec![],
            current: None,
            last_terminal: None,
            tools: Default::default(),
            groups: vec![],
            group: 0,
            last_tab: None,
            keys: Rc::new(palette::Bindings::load(cx.platform_info().os)),
            docks: Docks::new(project),
            walk: None,
            swallow_held: false,
            incoming: None,
            board: None,
            feeds: Default::default(),
            messages: Default::default(),
            program_notices: Default::default(),
            geometry: Geometry::default(),
            zoomed: None,
            drag: None,
            title_drag: Default::default(),
            scroll: ScrollHandle::new(),
            launcher: Default::default(),
            tools_button: Default::default(),
            bell: Default::default(),
            capturing: false,
            notice: None,
            input_menu: None,
            view_menu: None,
            sessions: panel::SessionState::new(cx),
            host_work: Vec::new(),
            panel: None,
            panel_motion: Default::default(),
            panel_delay: None,
            dialog: None,
            panel_focus: cx.focus_handle(),
            nowhere: cx.focus_handle(),
            panel_first: cx.focus_handle().tab_stop(true),
            panel_return: None,
            scroll_shot: None,
            search: Default::default(),
            resume: Default::default(),
        };
        tabs.resume.keep_saving(window, cx);
        cx.observe_self(|tabs, cx| tabs.close_program_notices(cx))
            .detach();
        cx.on_release(|tabs, cx| {
            tabs.withdraw_messages(cx);
            tabs.questions.withdraw(cx);
            tabs.end_walk(cx);
        })
        .detach();
        if tabs.launchers.is_some() {
            match Self::listen(window, cx) {
                Ok(listener) => tabs.control = Some(listener),
                Err(e) => eprintln!("Window automation unavailable. {e}"),
            }
        }
        tabs.check_keychain(cx);
        crate::views::bookmarks::refresh(cx);
        tabs.load_window_events("window-opened", window, cx);
        let mut fullscreen = crate::platform::window::FullscreenRestore::default();
        cx.observe_window_bounds(window, move |tabs: &mut Self, w, cx| {
            if !fullscreen.pending(w, cx) {
                tabs.scroll.scroll_to_item(tabs.group);
                tabs.reflow(w, cx);
                tabs.update_window_events(w, cx);
            }
        })
        .detach();
        cx.observe_window_activation(window, |tabs, w, cx| {
            tabs.update_window_events(w, cx);
            let focused = w.is_window_active();
            tabs.focused = focused;
            if focused && let Some(number) = tabs.window_number() {
                // Without it, files from a file manager open in another window.
                let _ = gladterm_control::note_active(number);
            }
            tabs.see_messages(cx);
            tabs.read_visible(cx);
            if focused {
                crate::views::bookmarks::refresh(cx);
                board::withdraw_group(cx);
            }
            tabs.withdraw_popups(cx);
            if focused {
                tabs.run_choice(w, cx);
            } else {
                tabs.title_drag = Default::default();
                tabs.dismiss_menu(w, cx);
                tabs.leave_bars(w, cx);
                tabs.stop_typing(w, cx);
            }
        })
        .detach();
        cx.observe_global::<board::ReadAlerts>(Self::sync_read)
            .detach();
        let owner = cx.weak_entity();
        window.on_window_should_close(cx, move |w, cx| {
            owner
                .update(cx, |tabs, cx| tabs.should_close(w, cx))
                .unwrap_or(true)
        });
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
            Placement::First(_) | Placement::Tab | Placement::FromSessions | Placement::Chat(_) => {
                self.groups.push(Group::new(id));
            }
            Placement::Split(axis, before) | Placement::ChatSplit(_, axis, before) => {
                let group = &mut self.groups[self.group];
                group.tree.split(group.selected, id, axis, before);
            }
        }
        self.push(id, route, session, settings, window, cx);
        self.current = Some(self.pages.len() - 1);
        let launch =
            matches!(placement, Placement::First(_)) && !matches!(self.panel, Some(Panel::Closing));
        self.finish_pending(None, window, cx);
        if launch {
            self.start_window_script(cx);
        }
    }

    fn start_window_script(&self, cx: &mut Context<Self>) {
        if self.control.is_some()
            && let Some(bin) = &self.launchers
            && std::env::var_os("GLADTERM_WINDOW_STARTUP").is_some()
        {
            Self::startup(bin.join(gladterm_control::program_name("gladterm")), cx);
        }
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
        if route == self.primary {
            self.primary_instance = Some(session.instance.clone());
        }
        self.forget_closed(&session, window, cx);
        let tabs = cx.weak_entity();
        let client = cx.new(|cx| Client::new(tabs, route, session, settings, window, cx));
        self.restore_draft(&client, cx);
        self.attach_client(id, client, window, cx);
    }

    /// Start a terminal for a command. Unlike `connect_with` it shows no panel and
    /// selects nothing, so several can run at once and beside an open dialog. The
    /// caller checks the permission first. Then add it with `insert_quietly`. Run
    /// both in one task and `settle` it, or a caller that leaves loses the session.
    fn start_quietly(
        &self,
        quiet: Quiet,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Task<anyhow::Result<(Route, wire::Session)>> {
        let origin = quiet.origin.unwrap_or_else(|| self.launch_origin(cx));
        let route = origin.route.clone();
        let start = Start {
            route: origin.route,
            instance: origin.instance,
            parent: origin.parent,
            resume: quiet.attach,
            reader: None,
            entry: None,
            argv: quiet.argv,
            cwd: quiet.cwd,
            dims: quiet.dims,
        };
        cx.spawn_in(window, async move |this, cx| {
            let (reader, entry) = match (quiet.entry, quiet.agent) {
                (Some((reader, agent)), _) => (Some(reader), Some(agent)),
                (None, Some(name)) => {
                    let find = async move { launcher::acp::reader(&name) };
                    (Some(cx.background_spawn(find).await?), None)
                }
                (None, None) => (quiet.adapter, None),
            };
            let start = Start {
                reader,
                entry,
                ..start
            };
            let job = this.update_in(cx, |tabs, w, cx| tabs.start_session(start, w, cx))?;
            Ok((route, job.await?))
        })
    }

    /// Add a started session without selecting it. The caller puts the returned
    /// key in a tab or split and then calls `refresh_layout`.
    fn insert_quietly(
        &mut self,
        route: Route,
        session: wire::Session,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.next_key += 1;
        let settings = Settings {
            metrics: grid::Metrics::configured(cx, None),
            ..Settings::default()
        };
        self.push(self.next_key, route, session, settings, window, cx);
        self.next_key
    }

    /// Finish a change even if the caller of the command leaves meanwhile.
    fn settle<T: 'static>(
        work: gpui::Task<anyhow::Result<T>>,
        cx: &mut Context<Self>,
    ) -> gpui::Task<anyhow::Result<T>> {
        let (tx, rx) = async_channel::bounded(1);
        cx.spawn(async move |_, _| {
            let _ = tx.try_send(work.await);
        })
        .detach();
        cx.spawn(async move |_, _| rx.recv().await?)
    }

    /// The host, folder and service of the terminal in a pane.
    fn origin_of(&self, pane: u64, cx: &App) -> Option<LaunchOrigin> {
        let (_, page) = self.pages.iter().find(|(key, _)| *key == pane)?;
        let page = page.read(cx);
        Some(LaunchOrigin {
            route: page.route.clone(),
            instance: Some(page.view.instance.clone()),
            parent: Some(page.view.id),
        })
    }

    fn attach_client(
        &mut self,
        id: u64,
        client: Entity<Client>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let actions = cx.subscribe_in(&client, window, Self::action);
        // The global toolbar depends on mode changes, not on terminal frames.
        let mut state = client.read(cx).toolbar_state(cx);
        let mut activity = client.read(cx).live_activity();
        let named = |page: &Client| page.chat.as_ref().and_then(|chat| chat.named.clone());
        let mut name = named(client.read(cx));
        let toolbar = cx.observe(&client, move |tabs, child, cx| {
            let child = child.read(cx);
            let next = child.toolbar_state(cx);
            let next_activity = child.live_activity();
            let next_name = named(child);
            if name != next_name {
                name = next_name;
                cx.notify();
            }
            if activity != next_activity {
                activity = next_activity;
                tabs.sync_activity(cx);
                // The tab shows it as well.
                cx.notify();
            }
            if state != next {
                state = next;
                if tabs.active_page().is_some_and(|p| p.0 == id) {
                    cx.notify()
                }
            }
        });
        client.update(cx, |p, _| p.owner_observers = Some([actions, toolbar]));
        self.pages.push((id, client));
    }

    fn title(&mut self, window: &mut Window, cx: &App) {
        self.update_window_events(window, cx);
        let Some((_, page)) = self.active_page() else {
            let title = self.window_title.clone().unwrap_or_else(|| {
                if self.groups.is_empty() {
                    "GladTerm".into()
                } else {
                    format!("GladTerm · {}", self.tab_title(self.group, cx))
                }
            });
            window.set_window_title(&title);
            return;
        };
        let page = page.read(cx);
        let watching = page.view.watching();
        let custom = self
            .events
            .as_ref()
            .and_then(|e| e.labels.title.as_ref())
            .or(self.window_title.as_ref());
        let mut title = if let Some(name) = custom {
            if watching {
                format!("{name} · {}", crate::i18n::tr("Watching"))
            } else {
                name.clone()
            }
        } else {
            let mode = if watching { "Watching" } else { "Session" };
            crate::i18n::msg("GladTerm · {} {}", &[&crate::i18n::tr(mode), &page.view.id])
        };
        if let Some(host) = page.route.host() {
            title.push_str(" · ");
            title.push_str(&host.target);
        }
        if custom.is_none()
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
        if self.panel.is_some() || self.active_page().is_none_or(|(_, page)| page != source) {
            return;
        }
        // A replacement service may now own the same socket path.
        if matches!(
            action,
            Action::Open
                | Action::ForegroundAcp
                | Action::Launch(..)
                | Action::Visit(_)
                | Action::Access
        ) && matches!(source.read(cx).mode, Mode::Disconnected)
        {
            return source.update(cx, |page, cx| {
                page.status(
                    "Disconnected. Restore the connection and press F5 to reconnect.",
                    cx,
                );
            });
        }
        self.perform_action(action.clone(), window, cx);
    }

    fn perform_action(&mut self, mut action: Action, window: &mut Window, cx: &mut Context<Self>) {
        // A second click can come from a frame that still shows a closed tab.
        let here = |i: usize| (i < self.groups.len()).then_some(i);
        if !action.follow(&here, &Default::default()) {
            return;
        }
        match action {
            Action::Run(cmd) => self.command(cmd, window, cx),
            Action::PluginOff(id) => {
                let off = self.turn_off_plugins(id, window, cx);
                cx.spawn(async move |tabs, cx| {
                    if let Err(e) = off.await {
                        let notice = notice::Notice::message(e.to_string());
                        let _ = tabs.update(cx, |tabs, cx| tabs.set_notice(Some(notice), cx));
                    }
                })
                .detach();
            }
            Action::ChatPath(path, line, column) => {
                self.open_chat_path(path, line, column, window, cx)
            }
            Action::ChatArchive(path) => {
                if !self.tool_composing(cx) {
                    self.open_chat_archive(path, window, cx);
                }
            }
            Action::OpenLocation(path, line, column) => {
                if let Some(root) = path.parent().map(ToOwned::to_owned) {
                    self.ensure_views(crate::views::Kind::Editor, window, cx)
                        .update(cx, |views, cx| {
                            views.open_location(root, path, Some(line), column, cx);
                        });
                }
            }
            Action::HostLocation(place) => self.location_on_host(place, window, cx),
            Action::OpenPicture(path) if !crate::views::fits(&path) => {
                self.open_tall_picture(path, cx);
            }
            Action::OpenPicture(path) | Action::ShowPicture(path) => {
                self.ensure_views(crate::views::Kind::Editor, window, cx)
                    .update(cx, |views, cx| views.open_picture(path, cx));
            }
            Action::PlayVideo(path, click) => {
                self.ensure_views(crate::views::Kind::Editor, window, cx)
                    .update(cx, |views, cx| views.play_video(path, click, cx));
            }
            Action::UsePicture(picture, how) => self.use_picture(picture, how, window, cx),
            Action::ForegroundAcp => {
                let Some((adapter, cwd)) = self
                    .active_page()
                    .and_then(|(_, p)| p.read(cx).acp_offer.clone())
                else {
                    return;
                };
                self.connect_with(
                    None,
                    Placement::Chat(adapter),
                    Some(control::Launch {
                        cwd,
                        ..Default::default()
                    }),
                    window,
                    cx,
                );
            }
            Action::ConnectionLog(key) => {
                let page = self.pages.iter().find(|(id, _)| *id == key);
                if let Some(page) = page.map(|(_, page)| page.clone()) {
                    self.select_view(key, window, cx);
                    page.update(cx, |page, cx| page.terminal(window, cx));
                }
            }
            Action::Launch(reader, split) => self.launch_at(reader.as_deref(), split, window, cx),
            Action::Visit(place) => self.visit(place, window, cx),
            Action::OpenMessage(number, place) => self.open_message(number, place, window, cx),
            Action::ZoomPane => self.toggle_zoom(window, cx),
            Action::Capture(view) => self.capture_view(view, window, cx),
            Action::NewWindow(reader) => self.new_program_window(reader, window, cx),
            Action::RenameTab(i) => self.open_titles(i, window, cx),
            Action::MoveTab(from, to) => self.move_tab(from, to, window, cx),
            Action::ColorTab(i, color) => {
                self.groups[i].color = color;
                cx.notify();
            }
            Action::DuplicateTab(i) => self.show_duplicate(i, window, cx),
            Action::Reconnect => self.reconnect(window, cx),
            Action::Access => self.change_access(window, cx),
            Action::Open => self.connect(None, Placement::Tab, window, cx),

            Action::Select(id) => self.select_view(id, window, cx),
            Action::MoveDock(from, to) => self.move_dock(from, to, window, cx),
            Action::Unpin(side) => self.unpin(side, window, cx),
            Action::Pin(id, side) => self.pin_tool(id, side, window, cx),
            Action::Close(target) => self.request_close(target, window, cx),
        }
    }

    fn active_page(&self) -> Option<&(u64, Entity<Client>)> {
        self.current.map(|i| &self.pages[i])
    }

    fn terminal(&self) -> &(u64, Entity<Client>) {
        self.active_page().expect("terminal-only action")
    }

    fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoomed = match self.zoomed {
            None => self.groups.get(self.group).map(|g| g.selected),
            Some(_) => None,
        };
        self.refresh_layout(window, cx);
    }

    fn connect(
        &mut self,
        resume: Option<(u64, Access)>,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.connect_with(resume, placement, None, window, cx);
    }

    fn launch_origin(&self, cx: &App) -> LaunchOrigin {
        // A tool tab may have focus. Reuse the last terminal in this window
        // without silently switching a tool or a local automation request to SSH.
        let terminal = self.active_page().or_else(|| {
            let last = self.last_terminal?;
            self.pages.iter().find(|(key, page)| {
                if *key != last {
                    return false;
                }
                let page = page.read(cx);
                page.route == self.primary && !matches!(page.mode, Mode::Disconnected)
            })
        });
        if let Some((_, page)) = terminal {
            let page = page.read(cx);
            return LaunchOrigin {
                route: page.route.clone(),
                instance: Some(page.view.instance.clone()),
                parent: Some(page.view.id),
            };
        }
        // Keep the daemon identity even without a parent to inherit from.
        LaunchOrigin {
            route: self.primary.clone(),
            instance: self.pages.iter().find_map(|(_, page)| {
                let page = page.read(cx);
                (page.route == self.primary).then(|| page.view.instance.clone())
            }),
            parent: None,
        }
    }

    fn connect_with(
        &mut self,
        resume: Option<(u64, Access)>,
        placement: Placement,
        launch: Option<control::Launch>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let control::Launch {
            cwd,
            argv,
            reply,
            origin,
        } = launch.unwrap_or_default();
        // The picker can point at a different machine from the active tab.
        // Never inherit a directory or a launcher across that boundary.
        let origin = origin.unwrap_or_else(|| self.launch_origin(cx));
        let (route, instance, parent) = if let Placement::First(instance) = &placement {
            (self.primary.clone(), Some(instance.clone()), None)
        } else if matches!(placement, Placement::FromSessions) {
            let Some(sessions) = self.sessions.view.as_ref() else {
                return;
            };
            let parent = origin.parent.filter(|&id| {
                origin.route == sessions.route
                    && origin.instance.as_ref() == Some(&sessions.list.instance)
                    && sessions.list.index_of(id).is_some()
            });
            (
                sessions.route.clone(),
                Some(sessions.list.instance.clone()),
                parent,
            )
        } else {
            (origin.route, origin.instance, origin.parent)
        };
        let local = self.launchers.is_some() && route.host().is_none();
        let cwd = if matches!(placement, Placement::First(_)) && local {
            Some(self.docks.project.to_string_lossy().into_owned())
        } else {
            cwd
        };
        self.present(Panel::Busy, window, cx);
        let metrics = grid::Metrics::configured(cx, None);
        let job = self.start_session(
            Start {
                route: route.clone(),
                instance,
                parent,
                resume,
                reader: placement.agent().map(str::to_owned),
                entry: None,
                argv,
                cwd,
                dims: Some(metrics.dimensions(window.viewport_size(), cx)),
            },
            window,
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(session) => {
                    this.add(
                        route,
                        session,
                        Settings {
                            metrics,
                            ..Settings::default()
                        },
                        placement,
                        window,
                        cx,
                    );
                    if let Some(reply) = reply {
                        let _ = reply.try_send(Ok(serde_json::json!(
                            this.pane_info(this.pages.len() - 1, cx)
                        )));
                    }
                }
                Err(e) => {
                    if let Some(reply) = reply {
                        let _ = reply.try_send(Err(control::failure(e.into())));
                        return this.finish_pending(None, window, cx);
                    }
                    let what = match resume {
                        Some((id, _)) => msg("Cannot open {}", &[&msg("Session {}", &[&id])]),
                        None => tr("Could not start").into(),
                    };
                    let panel = Panel::failed(what, &e);
                    if let Some(host) = route.host()
                        && matches!(panel, Panel::Error(..))
                    {
                        return this.host_failed(host, e, window, cx);
                    }
                    this.finish_pending(Some(panel), window, cx);
                }
            });
        })
        .detach();
    }

    /// Start a program or attach a session. It changes nothing in the window.
    fn start_session(
        &self,
        start: Start,
        window: &Window,
        cx: &App,
    ) -> gpui::Task<std::io::Result<wire::Session>> {
        let Start {
            route,
            instance,
            parent,
            resume,
            reader,
            entry,
            argv: mut args,
            cwd,
            dims,
        } = start;
        let launchers = self.launchers.clone().filter(|_| route.host().is_none());
        let path = route.path().to_owned();
        let dims = dims.unwrap_or_else(|| {
            grid::Metrics::configured(cx, None).dimensions(window.viewport_size(), cx)
        });
        cx.background_spawn(async move {
            match resume {
                Some((id, access)) => {
                    wire::Session::connect(&path, id, access, instance.as_deref()).await
                }
                None => {
                    let (argv, events, launched) = match &reader {
                        Some(plugin) => {
                            launcher::command(plugin, entry, args, launchers.as_deref())?
                        }
                        None => {
                            if args.is_empty()
                                && let Some(bin) = launchers
                            {
                                args = crate::desktop_shell::argv(&bin);
                            }
                            (args, None, None)
                        }
                    };
                    let argv: Vec<_> = argv.iter().map(String::as_str).collect();
                    let mut session = wire::Session::spawn(
                        &path,
                        dims,
                        instance.as_deref(),
                        parent,
                        &argv,
                        events.as_deref(),
                        cwd.as_deref(),
                    )
                    .await?;
                    session.launched = launched;
                    Ok(session)
                }
            }
        })
    }

    // A disconnected tab retains only its local state. Re-open both sockets
    // against the original service and never replay pending input.
    fn reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The answer belongs to this tab, whichever is active by then.
        let page = self.terminal().1.downgrade();
        let client = self.terminal().1.read(cx);
        let id = client.view.id;
        let access = client.view.access;
        let route = client.route.clone();
        let instance = client.view.instance.clone();
        let secret = client.view.secret.clone();
        self.present(Panel::Busy, window, cx);
        let join = cx.background_spawn(async move {
            route.ensure().await?;
            wire::Session::reconnect(route.path(), id, access, &instance, secret).await
        });
        let load = cx.spawn_in(window, async move |this, cx| {
            let result = join.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                tabs.sessions.browse = None;
                let _ = page.update(cx, |client, cx| match result {
                    Ok(session) => {
                        let (view, frame, updates) = session.start(cx.background_executor());
                        client.view = view;
                        client.update_pacing(w, cx);
                        client.viewport = None;
                        let unconfirmed = std::mem::take(&mut client.unconfirmed);
                        // The agent may have exited or changed while offline.
                        client.change_inline(&frame, w, cx);
                        client.replace_frame(frame, w, cx);
                        client.listener = Client::listen(updates.clone(), w, cx);
                        client.updates = updates;
                        if client.view.watching() {
                            client.terminal(w, cx);
                        } else if unconfirmed {
                            client.pause(crate::chat::UNCONFIRMED, w, cx);
                        } else {
                            client.pause("Reconnected. No keystrokes replayed.", w, cx);
                        }
                    }
                    Err(e) => client.status(
                        crate::i18n::msg("Reconnect failed. {}   ·   F5 retries", &[&e]),
                        cx,
                    ),
                });
                tabs.follow_programs(w, cx);
                tabs.finish_pending(None, w, cx);
            });
        });
        self.sessions.browse = Some(load);
    }

    // Keep input suspended until the service processes all preceding commands.
    fn change_access(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.terminal().1.downgrade();
        let view = &self.terminal().1.read(cx).view;
        let next = if view.watching() {
            Access::Control
        } else {
            Access::Watch
        };
        let failed = move |reason: String| match next {
            Access::Control => Panel::Refused(tr("Could not take control").into(), reason),
            // Letting go only fails without a connection.
            Access::Watch => Panel::Error(reason, true),
        };
        let client = self.terminal().1.clone();
        let reply = match client.update(cx, |page, _| page.view.change_access(next)) {
            Ok(reply) => reply,
            Err(e) => return self.present(failed(e), window, cx),
        };
        self.present(Panel::Busy, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = reply
                .recv()
                .await
                .unwrap_or_else(|_| Err("Connection lost. Check the session list.".into()));
            let _ = this.update_in(cx, |tabs, window, cx| {
                let answer = match result {
                    Ok(answer) => answer,
                    Err(e) => return tabs.finish_pending(Some(failed(e)), window, cx),
                };
                let Some(client) = page.upgrade() else {
                    return tabs.finish_pending(None, window, cx);
                };
                client.update(cx, |page, cx| {
                    page.view.access = next;
                    page.view.tell_colors();
                    page.program_activity();
                    // A local watcher first learns about managed events on claim.
                    if next == Access::Control
                        && page.route.host().is_none()
                        && page.feed.is_none()
                        && let Some((path, plugin)) = answer.local_events(page.route.path())
                    {
                        page.bind_events(
                            super::feed::Location::Local(path),
                            plugin,
                            answer.directory,
                        );
                    }
                    // ChatView chooses its editor and foreground target by access.
                    if matches!(page.mode, Mode::Chat(_)) {
                        page.enable(window, cx);
                    }
                    // Another controller may have resized behind the picker
                    // while frame polling was suspended.
                    page.viewport = None;
                    page.status(page.terminal_help(), cx);
                });
                if next == Access::Control {
                    tabs.restore_draft(&client, cx);
                }
                tabs.finish_pending(None, window, cx);
            });
        })
        .detach();
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = None;
        if let Some((id, _)) = self.active_page() {
            return self.select_view(*id, window, cx);
        }
        if let Some(g) = self.groups.get(self.group) {
            return self.select_view(g.selected, window, cx);
        }
        self.title(window, cx);
        self.refresh_layout(window, cx);
        if self.sessions_visible() && self.sessions.view.is_some() {
            self.focus_sessions(window, cx);
        } else {
            window.focus(&self.panel_focus, cx);
        }
    }
}

impl Client {
    // An explicit socket can be forwarded. Resolve process paths only for
    // terminals connected to the desktop's own local daemon.
    pub(crate) fn local_terminal(&self, cx: &App) -> bool {
        self.route.host().is_none()
            && self
                .tabs
                .upgrade()
                .is_some_and(|tabs| tabs.read(cx).launchers.is_some())
    }

    pub(super) fn bind_inline(&mut self, inline: &wire::Inline) {
        use super::feed::Location;
        let native = Harness::lookup(&inline.reader).is_some();
        let location = if self.route.host().is_some() {
            if Harness::followed(&inline.reader).is_none() {
                return;
            }
            Location::Remote {
                socket: self.route.path().to_owned(),
                instance: self.view.instance.clone(),
                id: self.view.id,
            }
        } else {
            if !native && crate::worker::profile::acp_name(&inline.reader).is_none() {
                return;
            }
            let Some(path) = inline.local_path(self.route.path()) else {
                return;
            };
            Location::Local(path)
        };
        self.bind_events(
            location,
            inline.reader.clone(),
            Some(inline.directory.clone()),
        );
        if native && let Some(chat) = self.chat.as_mut() {
            chat.open_when_ready = false;
        }
    }

    // A foreground job can exit without writing anything. Query only the active
    // local terminal, independently of PTY output and the Sessions pane.
    fn watch_program(window: &mut Window, cx: &mut Context<Self>) -> ProgramWatch {
        ProgramWatch::new(|pace| Self::ask_program(pace, window, cx))
    }

    /// Something happened that can come with another foreground program.
    pub(crate) fn program_activity(&self) {
        if let Some(watch) = &self.program_watch {
            watch.activity();
        }
    }

    fn ask_program(
        mut pace: program_watch::Pace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            let mut last: Option<wire::Foreground> = None;
            loop {
                pace.next().await;
                match this.update_in(cx, |_, window, _| window.is_visible()) {
                    Ok(true) => {}
                    Ok(false) => {
                        pace.rest().await;
                        continue;
                    }
                    Err(_) => break,
                }
                let Ok(query) = this.read_with(cx, |page, _| {
                    if !page.active
                        || page.area.is_none()
                        || page.view.watching()
                        || page.frame.exit.is_some()
                    {
                        return None;
                    }
                    // An early Chat click can observe the launcher before it
                    // hands the new PTY to Claude or Codex. Bind only once.
                    let guarded = page.feed.as_ref().is_some_and(crate::feed::Source::guarded);
                    let pending = match &page.mode {
                        _ if page.direct_group().is_some() => None,
                        // Of a managed Claude Code only its name can change.
                        Mode::Terminal if page.feed.is_none() || guarded => None,
                        Mode::Chat(crate::Projection::Events { target, .. }) => {
                            let name =
                                Harness::lookup(&page.frame.inline.as_ref()?.reader)?.program();
                            if target.as_ref().is_some_and(|job| job.program == name) {
                                return None;
                            }
                            Some(name)
                        }
                        _ => return None,
                    };
                    let phase = crate::chat::agy_phase(&page.frame);
                    Some((
                        page.view.foreground().ok(),
                        pending,
                        phase,
                        page.direct_group(),
                        guarded,
                    ))
                }) else {
                    break;
                };
                let Some((query, pending, phase, bound, guarded)) = query else {
                    pace.answered(true);
                    continue;
                };
                let target = match query {
                    Some(rx) => rx
                        .recv()
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .and_then(|r| r.target),
                    None => None,
                };
                pace.answered(target == last);
                last.clone_from(&target);
                if let Some(name) = pending {
                    if let Some(job) = target.filter(|job| job.program == name) {
                        let _ = this.update(cx, |page, cx| {
                            if page.frame.inline.as_ref().is_some_and(|i| i.reader == name)
                                && let Mode::Chat(crate::Projection::Events { target, .. }) =
                                    &mut page.mode
                            {
                                *target = Some(job);
                                cx.notify();
                            }
                        });
                    }
                    continue;
                }
                let claude = target.as_ref().filter(|job| job.program == "claude");
                if let Some(group) = claude.map(|job| job.group) {
                    // An open Chat looks by itself.
                    let name = cx
                        .background_spawn(async move { transcript::Claude::name(group) })
                        .await;
                    let _ = this.update(cx, |page, cx| {
                        if let Ok(name) = name
                            && matches!(page.mode, Mode::Terminal)
                        {
                            page.note_name(name, cx);
                        }
                    });
                }
                if guarded {
                    continue;
                }
                let offer = cx
                    .background_spawn(async move {
                        let job = target?;
                        let program =
                            crate::platform::process::launcher_name(job.group, job.program);
                        let mut native = Harness::in_terminal(&program);
                        // Chat needs proof of the conversation in this terminal.
                        let known = native != Some(Harness::Agy)
                            || bound == Some(job.group) && transcript::Agy::starts(job.group)
                            || transcript::Agy::locate(job.group, phase).is_some();
                        if !known {
                            native = None;
                        }
                        if native.is_none() && !crate::agents::Kind::Acp.known(&program) {
                            return None;
                        }
                        let cwd = crate::platform::process::working_directory(job.group)
                            .ok()
                            .and_then(|path| path.into_os_string().into_string().ok());
                        let elsewhere = !known && transcript::Agy::elsewhere(job.group);
                        Some((job.group, native, program, cwd, elsewhere))
                    })
                    .await;
                if this
                    .update_in(cx, |page, window, cx| {
                        if !page.active || page.frame.inline.is_some() {
                            return;
                        }
                        if let Some(group) = page.direct_group() {
                            // An open Chat finds out itself when its
                            // conversation is gone.
                            let open = !matches!(page.mode, Mode::Terminal);
                            let plugin = page.feed.as_ref().map(|feed| feed.plugin.as_str());
                            if offer.as_ref().is_some_and(|(pid, h, program, ..)| {
                                *pid == group
                                    && (h.is_some() || open && plugin == Some(program.as_str()))
                            }) {
                                return;
                            }
                            page.leave_agent(window, cx);
                        }
                        if page.feed.is_some() {
                            return;
                        }
                        let elsewhere = matches!(offer, Some((.., true)));
                        let acp = match offer {
                            Some((pid, Some(h), _, cwd, _)) => {
                                // A native TUI already owns this PTY. Never launch another
                                // process when its shell did not install the event hooks.
                                page.bind_events(
                                    crate::feed::Location::Direct(pid),
                                    h.program().to_owned(),
                                    cwd,
                                );
                                if let Some(chat) = &mut page.chat {
                                    chat.open_when_ready = false;
                                }
                                if crate::feed::is_no_conversation(&page.notice) {
                                    page.notice.clear();
                                }
                                cx.notify();
                                return;
                            }
                            Some((_, None, program, cwd, _)) => {
                                Some((format!("acp:{program}"), cwd))
                            }
                            None => None,
                        };
                        if page.acp_offer != acp || page.elsewhere != elsewhere {
                            page.acp_offer = acp;
                            page.elsewhere = elsewhere;
                            if page.notice == crate::ACP_HINT
                                || crate::feed::is_no_conversation(&page.notice)
                            {
                                page.notice.clear();
                            }
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
    }

    fn bind_events(
        &mut self,
        location: super::feed::Location,
        plugin: String,
        directory: Option<String>,
    ) {
        self.acp_offer = None;
        self.chat = crate::chat::Chat::new(&plugin, directory).map(Box::new);
        if matches!(self.mode, Mode::Terminal)
            && crate::worker::profile::acp_name(&plugin).is_some()
        {
            self.mode = Mode::Sleeping;
        }
        self.feed = Some(super::feed::Source {
            location,
            draft: self.chat.is_some(),
            plugin,
        });
    }

    fn new(
        tabs: gpui::WeakEntity<Tabs>,
        route: Route,
        mut session: wire::Session,
        settings: Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let binding = if route.host().is_some() {
            session.remote_chat.map(|h| {
                (
                    super::feed::Location::Remote {
                        socket: route.path().to_owned(),
                        instance: session.instance.clone(),
                        id: session.id,
                    },
                    h.program().to_owned(),
                )
            })
        } else {
            session
                .events
                .take()
                .map(|(path, plugin)| (super::feed::Location::Local(path), plugin))
        };
        let directory = session.directory.take();
        let launched = session.launched.take();
        let (view, frame, updates) = session.start(cx.background_executor());
        let focus = cx.focus_handle();
        cx.on_release(|this, cx| {
            for image in crate::grid::pictures::unused(&this.frame.pictures, &Vec::new()) {
                cx.drop_image(image, None)
            }
        })
        .detach();
        let restore_chat = settings.rich && (binding.is_some() || frame.inline.is_some());
        let mut client = Client {
            tabs,
            _window_observers: Self::observe_window(window, cx),
            owner_observers: None,
            listener: Self::listen(updates.clone(), window, cx),
            updates,
            route,
            active: false,
            program_watch: None,
            area: None,
            focus,
            ime: crate::platform::input::InputMethod::detect(cx),
            notice: String::new(),
            view,
            viewport: Some((frame.cols, frame.rows)),
            plugin_strip_height: 0.,
            size_hint: None,
            refusal: None,
            leaving: None,
            cursor_timer: None,
            picture_timer: None,
            frame: frame.into(),
            chat: None,
            acp_offer: None,
            elsewhere: false,
            launched,
            recognized: None,
            named: None,
            place: None,
            menu: None,
            feed: None,
            mode: if restore_chat {
                Mode::Sleeping
            } else {
                Mode::Terminal
            },
            handoff: None,
            swallow_held: false,
            question_seen: Default::default(),
            ime_check: None,
            unconfirmed: false,
            grid: Grid::new(settings.metrics),
            conversation: ChatView::new(cx),
            agent: Default::default(),
            quiet: false,
            speech: None,
        };
        if let Some(inline) = client.frame.clone().inline.as_deref() {
            client.bind_inline(inline);
        } else if let Some((location, plugin)) = binding {
            client.bind_events(location, plugin, directory);
        }
        if client.chat_off(cx) {
            client.mode = Mode::Terminal;
        }
        client.notice = client.terminal_help().into();
        cx.subscribe(&client.conversation.editor, Client::refuse_picture)
            .detach();

        client
    }

    fn observe_window(window: &mut Window, cx: &mut Context<Self>) -> [gpui::Subscription; 3] {
        [
            cx.observe_window_activation(window, Self::activation),
            cx.observe_window_visibility(window, |this, _, w, cx| this.update_pacing(w, cx)),
            cx.observe_window_display(window, Self::update_pacing),
        ]
    }

    fn update_pacing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.program_activity();
        self.view.set_pacing(
            self.area.is_some() && window.is_visible(),
            window.refresh_interval(cx),
        )
    }

    fn listen(
        updates: async_channel::Receiver<Result<wire::Frame, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(message) = updates.recv().await {
                if this
                    .update_in(cx, |client, window, cx| match message {
                        Ok(frame) => client.update(frame, window, cx),
                        Err(e) => {
                            client.view.saw_error();
                            if e == crate::input::PASTE_BLOCKED {
                                return client.refuse(crate::input::PASTE_BLOCKED, cx);
                            }
                            // Pausing drops the task that waits for the reply.
                            client.unconfirmed |= matches!(client.mode, Mode::Sending { .. });
                            client.pause(&e, window, cx)
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = this.update_in(cx, |client, window, cx| {
                client.unconfirmed |= matches!(client.mode, Mode::Sending { .. })
                    || client.chat.as_ref().is_some_and(|chat| chat.sending);
                client.switch(Mode::Disconnected, window, cx);
                client.status(
                    "Offline. Restore the connection, then press F5 to reconnect this tab.",
                    cx,
                );
            });
        })
    }

    /// Hide the tab. Chat first learns what became of a message on its way.
    fn rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let unreported = self.chat.as_ref().is_some_and(|chat| chat.unreported());
        if !matches!(self.mode, Mode::Chat(_)) || !unreported {
            return self.hide(window, cx);
        }
        self.blur(cx);
        self.area = None;
        cx.spawn_in(window, async move |this, cx| {
            async_io::Timer::after(std::time::Duration::from_millis(250)).await;
            let _ = this.update_in(cx, |page, window, cx| {
                if page.area.is_none() {
                    page.rest(window, cx);
                }
            });
        })
        .detach();
    }

    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.blur(cx);
        self.area = None;
        self.grid.drop_layouts();
        self.view.set_pacing(false, None);
        if matches!(self.mode, Mode::Chat(_)) {
            self.conversation.keep_place();
            self.switch(Mode::Sleeping, window, cx);
        }
    }
}
