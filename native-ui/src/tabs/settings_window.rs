//! One settings window per workspace. The main window keeps its own focus and PTYs.
mod indexes;
mod reset;
use super::input_menu::Host as _;
mod search;
use super::{
    Panel, Tabs,
    child_window::{self, ChildWindow},
    palette::{Bindings, Palette},
    picker::Picker,
    preferences::{
        Editor,
        catalog::{CATALOG, Icon, Widget},
    },
    remote::{Host, Hosts},
    toolbar,
};
use crate::{
    button::{ring_color, set_reach, step},
    context_menu::matches_shortcut,
    i18n::{shortcut, tr},
    platform::{shortcuts as keys, window::TitleDrag},
    theme::{Preferences, Theme},
};
use gladterm_control::Action as Cmd;
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, Modifiers, MouseButton, Role, Window,
    WindowHandle, WindowOptions, div, prelude::*, px, rgb,
};
use std::{path::PathBuf, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Page {
    Appearance,
    Fonts,
    Terminal,
    Acp,
    Language,
    Hosts,
    Plugins,
    Keys,
    Search,
    Tools,
    Permissions,
    About,
}

impl Page {
    fn command(cmd: Cmd) -> Option<Self> {
        match cmd {
            Cmd::Hosts => Some(Self::Hosts),
            Cmd::Plugins => Some(Self::Plugins),
            Cmd::Keys => Some(Self::Keys),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        &self.section().title
    }
    fn icon(self) -> Div {
        match self.section().icon {
            Icon::Palette => crate::icon!("palette", 18.),
            Icon::Languages => crate::icon!("languages", 18.),
            Icon::Type => crate::icon!("type", 18.),
            Icon::Bot => crate::icon!("bot", 18.),
            Icon::Server => crate::icon!("server", 18.),
            Icon::Plug => crate::icon!("plug", 18.),
            Icon::Terminal => crate::icon!("terminal", 18.),
            Icon::Search => {
                crate::icons::symbol("search", include_bytes!("../../../assets/search.svg"), 18.)
            }
            Icon::Shield => crate::icon!("shield-check", 18.),
            Icon::Wrench => crate::icon!("wrench", 18.),
            Icon::Info => crate::icon!("info", 18.),
            Icon::Keyboard => crate::icon!("keyboard", 18.),
        }
    }
}

// Extend the scroll area into the card padding without narrowing the form.
// The 11 px thumb hitbox then clears even right-aligned controls.
pub(super) fn scroll_gutter(area: gpui::Stateful<Div>) -> gpui::Stateful<Div> {
    let gutter = px(14.);
    area.mr(-gutter).pr(gutter)
}

pub(super) struct SettingsWindow {
    pub(super) main: WindowHandle<Tabs>,
    /// A copy, see `child_window`.
    pub(super) keys: Rc<Bindings>,
    pub(super) page: Page,
    pub(super) editor: Editor,
    pub(super) hosts: Hosts,
    pub(super) shortcuts: Palette,
    pub(super) plugins: Option<Picker>,
    pub(super) plugin_load: Option<gpui::Task<()>>,
    pub(super) launchers: Option<PathBuf>,
    pub(super) focus: FocusHandle,
    help: bool,
    pub(super) input_menu: Option<Box<super::input_menu::InputMenu>>,
    pub(super) dialog: Option<gpui::Entity<super::dialog::Dialog>>,
    search: search::Search,
    indexes: indexes::Indexes,
    drag: TitleDrag,
    wordmark: super::welcome::Logo,
    sections: gpui::ScrollHandle,
}

impl Tabs {
    pub(super) fn host_failed(
        &mut self,
        host: &Host,
        error: std::io::Error,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closing = matches!(self.panel, Some(Panel::Closing));
        self.finish_pending(None, w, cx);
        if !closing {
            let failed = Some((host.clone(), error));
            drop(self.settings(Some(Page::Hosts), failed, true, w, cx));
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn settings_from_menu(cx: &mut App) {
        // A menu action can arrive while its window handles the key.
        cx.defer(|cx| {
            let active = cx.active_window().and_then(|w| w.downcast::<Self>());
            let main = active.or_else(|| cx.windows().iter().find_map(|w| w.downcast::<Self>()));
            if let Some(main) = main {
                let _ = main.update(cx, |tabs, w, cx| tabs.open_settings(Cmd::Settings, w, cx));
            }
        });
    }

    /// Close every window by the rules of its close button.
    #[cfg(target_os = "macos")]
    pub(crate) fn quit(cx: &mut App) {
        cx.defer(|cx| {
            // Its edits would go with the last window. Keep the others, too.
            if SettingsWindow::show_edits(cx) {
                return;
            }
            for window in cx.windows() {
                if let Some(main) = window.downcast::<Self>() {
                    let _ = main.update(cx, |tabs, w, cx| {
                        if tabs.should_quit(w, cx) {
                            w.remove_window();
                        } else {
                            // The Dock can ask while another application is active.
                            w.activate_window();
                        }
                    });
                }
            }
        });
    }

    /// Quit now if no window is left. A logout asks nothing unless work would
    /// be lost, and keeps the layout.
    #[cfg(target_os = "macos")]
    pub(crate) fn may_quit(cx: &mut App, session_ends: bool) -> bool {
        let ready = if session_ends {
            !Self::work_is_open(cx) && Self::save_all_at_logout(cx)
        } else {
            SettingsWindow::edited(cx).is_none()
                && !(cx.windows().iter()).any(|w| w.downcast::<Self>().is_some())
        };
        if !ready {
            cx.activate(true);
            Self::quit(cx);
        }
        ready
    }

    /// The same for Windows, where the user can still go back or end the session
    /// all the same. No window without unsaved work closes before that.
    #[cfg(windows)]
    pub(crate) fn session_ends(
        cx: &mut App,
        certain: bool,
    ) -> crate::platform::session_end::SessionAnswer {
        use crate::platform::session_end::SessionAnswer::{Agree, Refuse};
        if !certain && Self::work_is_open(cx) {
            cx.defer(Self::ask_about_work);
            return Refuse(Some(tr("Unsaved changes").to_string()));
        }
        // Only the end of a file operation is still missing if this fails.
        if Self::save_all_at_logout(cx) || certain {
            Agree
        } else {
            Refuse(None)
        }
    }

    /// Each window with unsaved work asks as if it closed.
    #[cfg(windows)]
    fn ask_about_work(cx: &mut App) {
        if SettingsWindow::show_edits(cx) {
            return;
        }
        for main in cx.windows().iter().filter_map(|w| w.downcast::<Self>()) {
            let _ = main.update(cx, |tabs, w, cx| {
                if tabs.unsaved_since(&[], &super::unsaved::Going::Window, cx) {
                    tabs.should_close(w, cx);
                    w.activate_window();
                }
            });
        }
    }

    /// Whether the end of the session would lose something in any window.
    #[cfg(any(target_os = "macos", windows))]
    fn work_is_open(cx: &mut App) -> bool {
        let windows = cx.windows();
        SettingsWindow::edited(cx).is_some()
            || (windows.iter().filter_map(|w| w.downcast::<Self>())).any(|main| {
                main.update(cx, |tabs, _, cx| {
                    tabs.search_saving(cx) || tabs.has_unsaved(cx)
                })
                .unwrap_or(true)
            })
    }

    /// Keep the layout and the conversations of all windows. False if a file
    /// operation has to end first.
    #[cfg(any(target_os = "macos", windows))]
    fn save_all_at_logout(cx: &mut App) -> bool {
        Self::learn_at_logout(cx);
        // All windows together.
        let until = std::time::Instant::now() + super::workspace::LOGOUT;
        let mut ready = true;
        for main in cx.windows().iter().filter_map(|w| w.downcast::<Self>()) {
            let saved = main.update(cx, |tabs, w, cx| tabs.save_at_logout(until, w, cx));
            ready &= saved.unwrap_or(false);
        }
        ready
    }

    pub(crate) fn desktop_closed(cx: &mut App, id: gpui::WindowId) {
        let windows = cx.windows();
        let Some(next) = windows
            .iter()
            .filter(|h| h.window_id() != id)
            .find_map(|h| h.downcast::<Tabs>())
        else {
            cx.quit();
            return;
        };
        // Settings can outlive the window that opened it.
        if let Some(settings) = SettingsWindow::find(cx)
            && settings.window_id() != id
        {
            let _ = settings.update(cx, |s, _, cx| {
                if s.main.window_id() == id {
                    s.main = next;
                    cx.notify();
                }
            });
        }
    }

    pub(super) fn open_settings(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        drop(self.settings(Page::command(cmd), None, true, w, cx));
    }

    /// Without a page, the settings window keeps the last one. `activate` gives
    /// the keyboard to a window that is already open. The receiver gets the result
    /// once the window shows the page or could not open.
    pub(super) fn settings(
        &mut self,
        page: Option<Page>,
        failed: Option<(Host, std::io::Error)>,
        activate: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> async_channel::Receiver<anyhow::Result<()>> {
        let (done, opened) = async_channel::bounded(1);
        if activate {
            self.close_launcher(w, cx);
            self.dismiss_menu(w, cx);
            cx.notify();
        }
        let main = w.window_handle().downcast::<Tabs>().unwrap();
        let keys = self.keys.clone();
        let options = WindowOptions {
            focus: activate,
            ..child_window::options([936., 654.], [44., 14.], [680., 410.], w, cx)
        };
        let open =
            move |s: &mut SettingsWindow, w: &mut Window, cx: &mut Context<SettingsWindow>| {
                s.main = main;
                s.keys = keys;
                if let Some((host, error)) = failed {
                    s.hosts.failed(&host, error, cx);
                }
                s.select(page.unwrap_or(s.page), w, cx);
                if activate {
                    w.activate_window();
                }
            };
        cx.defer(move |cx| {
            if let Some(child) = SettingsWindow::find(cx) {
                let _ = done.try_send(child.update(cx, open));
                return;
            }
            let window = cx.open_window(options, move |w, cx| {
                cx.new(|cx| {
                    SettingsWindow::watch_focus(w, cx);
                    let settings = cx.weak_entity();
                    w.on_window_should_close(cx, move |w, cx| {
                        let may = settings.update(cx, |s, cx| s.may_close(w, cx));
                        let may = may.unwrap_or(true);
                        if !may {
                            // It can be minimized or behind another window.
                            w.activate_window();
                        }
                        may
                    });
                    cx.observe_window_activation(w, |s: &mut SettingsWindow, w, cx| {
                        if w.is_window_active() {
                            s.read_again(w, cx);
                        }
                    })
                    .detach();
                    let tabs = main.read(cx).unwrap();
                    let (keys, launchers) = (tabs.keys.clone(), tabs.launchers.clone());
                    let mut s = SettingsWindow {
                        main,
                        page: Page::Appearance,
                        editor: SettingsWindow::preferences(cx),
                        hosts: Hosts::new(cx),
                        shortcuts: SettingsWindow::shortcuts(&keys, cx),
                        keys,
                        launchers,
                        plugins: None,
                        plugin_load: None,
                        focus: cx.focus_handle(),
                        help: false,
                        input_menu: None,
                        dialog: None,
                        search: search::Search::new(cx),
                        indexes: Default::default(),
                        drag: TitleDrag::Idle,
                        wordmark: Default::default(),
                        sections: Default::default(),
                    };
                    open(&mut s, w, cx);
                    // A pressed button can disappear with its row or page, also
                    // while another window is active. Keys need a new place.
                    cx.on_focus_lost(w, |s, w, cx| {
                        if s.dialog.is_none() {
                            w.focus(&s.focus, cx);
                        }
                    })
                    .detach();
                    s
                })
            });
            cx.spawn(async move |_| {
                let result = window.await.map(drop);
                if let Err(unheard) = done.try_send(result)
                    && let Err(e) = unheard.into_inner()
                {
                    eprintln!("Settings did not open. {e}");
                }
            })
            .detach();
        });
        opened
    }
}

impl SettingsWindow {
    pub(super) fn find(cx: &App) -> Option<WindowHandle<Self>> {
        let mut windows = cx.windows().into_iter();
        // One that is about to close has another view.
        windows.find_map(|h| {
            h.downcast()
                .filter(|h: &WindowHandle<Self>| h.read(cx).is_ok())
        })
    }

    /// This window if it has edits that the end of the program would lose.
    pub(super) fn edited(cx: &App) -> Option<WindowHandle<Self>> {
        Self::find(cx).filter(|s| s.read(cx).is_ok_and(|s| s.unsaved(cx)))
    }

    /// Those edits as they are now.
    pub(super) fn edits(cx: &App) -> Option<String> {
        let settings = Self::edited(cx)?.read(cx).ok()?;
        Some(settings.editor.contents(cx) + &settings.hosts.contents(cx))
    }

    /// Bring them to the front. Returns whether there are any.
    pub(super) fn show_edits(cx: &mut App) -> bool {
        let edited = Self::edited(cx);
        edited.is_some_and(|s| s.update(cx, |_, w, _| w.activate_window()).is_ok())
    }

    /// Whether a form has edits that closing would lose.
    pub(super) fn unsaved(&self, cx: &App) -> bool {
        self.editor.edited(cx) || self.hosts.unsaved(cx)
    }

    pub(super) fn local(&self, cx: &App) -> bool {
        self.launchers.is_some()
            && self.main.read(cx).is_ok_and(|tabs| {
                tabs.active_page()
                    .is_some_and(|(_, p)| p.read(cx).route.host().is_none())
            })
    }

    pub(super) fn workspace(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        run: impl FnOnce(&mut Tabs, &mut Window, &mut Context<Tabs>),
    ) {
        if !self.may_close(w, cx) {
            return;
        }
        let opened = self.main.update(cx, |tabs, w, cx| {
            w.activate_window();
            if tabs.blocked(cx).is_some() {
                return false;
            }
            run(tabs, w, cx);
            true
        });
        if matches!(opened, Ok(true)) {
            child_window::leave(self.main, w, cx);
        }
    }

    pub(super) fn close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(w, cx) {
            child_window::close(self.main, w, cx);
        }
    }

    pub(super) fn select(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some()
            || self.editor.composing(cx)
            || self.hosts.composing(cx)
            || !self.shortcuts.can_navigate(cx)
        {
            return;
        }
        if self.editor.source.is_some() && !self.leave_source(true, w, cx) {
            return;
        }
        self.search.reset(cx);
        if !self.prepare_editor(page, w, cx) {
            return;
        }
        if page != Page::Hosts {
            self.hosts.stop_pairing(cx);
        }
        self.page = page;
        if let Some(row) = CATALOG.pages.iter().position(|spec| spec.id == page) {
            self.sections.scroll_to_item(row);
        }
        w.set_window_title(tr(match page {
            Page::Hosts => "GladTerm · Hosts",
            Page::Plugins => "GladTerm · Plugins",
            Page::Keys => "GladTerm · Keyboard shortcuts",
            _ => "GladTerm · Settings",
        }));
        if page == Page::About {
            self.check_service(cx);
        }
        match page {
            Page::Search => {
                w.focus(&self.focus, cx);
                self.indexes.run(None, cx);
            }
            Page::Hosts => self.hosts.focus(w, cx),
            Page::Keys => self.focus_shortcuts(w, cx),
            Page::Appearance
            | Page::Language
            | Page::Terminal
            | Page::Tools
            | Page::Permissions
            | Page::Plugins
            | Page::About => w.focus(&self.focus, cx),
            _ => {}
        }
        self.read_again(w, cx);
        cx.notify();
    }

    /// Another program can have changed the plugins or hosts since this page
    /// was last in use.
    fn read_again(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            // Without a list the first one or an installation is on its way.
            Page::Plugins if self.plugins.is_some() => self.pick_plugins(w, cx),
            Page::Hosts => self.hosts.read_again(cx),
            _ => {}
        }
    }

    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || !w.is_window_active() {
            return;
        }
        if self.theme_key(e, w, cx) {
            return;
        }
        let k = &e.keystroke;
        if matches_shortcut(e, "Alt+Shift+R")
            && !crate::platform::input::types_character(e, cx)
            && self.shortcuts.can_navigate(cx)
        {
            if !e.is_held {
                self.ask_reset(w, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.page == Page::Keys && !self.shortcuts.can_navigate(cx) {
            return self.shortcut_key(e, w, cx);
        }
        if self.editor.source.is_some() {
            if self.editor.composing(cx) {
                return;
            }
            if k.modifiers == Modifiers::secondary_key(cx) && k.key == "s" {
                self.save_source(w, cx);
                cx.stop_propagation();
            } else if k.modifiers == Modifiers::default() && k.key == "escape" {
                self.leave_source(false, w, cx);
                cx.stop_propagation();
            }
            return;
        }
        if self.filter_key(e, w, cx) {
            return;
        }
        let mut mods = k.modifiers;
        mods.shift = false;
        let next = if k.key == "tab" && mods == Modifiers::control() {
            let n = CATALOG.pages.len();
            let at = CATALOG
                .pages
                .iter()
                .position(|p| p.id == self.page)
                .unwrap();
            Some(CATALOG.pages[(at + if k.modifiers.shift { n - 1 } else { 1 }) % n].id)
        } else if k.modifiers == Modifiers::secondary_key(cx)
            && let [n @ b'0'..=b'9'] = k.key.as_bytes()
        {
            CATALOG
                .pages
                .get(usize::from((n - b'0' + 9) % 10))
                .map(|p| p.id)
        } else {
            self.keys.pressed(e).and_then(Page::command)
        };
        if let Some(page) = next {
            cx.stop_propagation();
            if !e.is_held {
                self.select(page, w, cx);
            }
            return;
        }
        if self.filtering(cx) {
            return self.preference_key(e, w, cx);
        }
        match self.page {
            Page::Keys => self.shortcut_key(e, w, cx),
            Page::Hosts => self.host_key(e, w, cx),
            Page::Search | Page::Plugins if self.stop_key(e, w, cx) => {}
            Page::Search => self.index_key(e, w, cx),
            Page::Plugins => {
                if k.modifiers == Modifiers::default() {
                    if k.key == "escape" {
                        self.close(w, cx);
                    } else {
                        self.plugin_key(&k.key, w, cx);
                    }
                    cx.stop_propagation();
                }
            }
            _ => self.preference_key(e, w, cx),
        }
    }

    /// Tab moves between the buttons of a page that does not number its controls.
    /// GPUI presses the focused one. Returns whether the page must ignore the key.
    pub(super) fn stop_key(
        &self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &e.keystroke;
        let plain = k.modifiers == Modifiers::default();
        match k.key.as_str() {
            "tab" if plain || k.modifiers == Modifiers::shift() => step(k.modifiers.shift, w, cx),
            "enter" | "space"
                if plain && !self.focus.is_focused(w) && !self.editor.in_agent_field(w, cx) =>
            {
                // A press that began before does not count.
                if !e.is_held {
                    return true;
                }
            }
            _ => return false,
        }
        cx.stop_propagation();
        true
    }
}

impl ChildWindow for SettingsWindow {
    fn drag(&mut self) -> &mut TitleDrag {
        &mut self.drag
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::speech::listen(w);
        if self.filtering(cx) {
            self.load_font_names(cx);
        }
        if (self.page == Page::Plugins || self.filtering(cx))
            && self.plugins.is_none()
            && self.plugin_load.is_none()
        {
            self.pick_plugins(w, cx);
        }
        let ui = Theme::get(cx).ui();
        let root = Self::root(&self.focus, cx);
        let root = self
            .with_input_menu(root, cx)
            // A reader hears the marked control only below a node with the focus.
            .id("settings")
            .role(Role::Group)
            .aria_label(tr("Settings"))
            .capture_key_down(cx.listener(Self::key));
        let root = self.follow_drag(root, w, cx);
        let action = |id: &'static str, label: &'static str, selected: bool| {
            child_window::action(id, label, cx).when(selected, |s| {
                s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
            })
        };
        let title = Self::title_bar(cx)
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("GladTerm · Settings")),
            )
            .when(self.editor.source.is_none(), |bar| {
                bar.child(
                    action("help", tr("Help"), self.help)
                        .child(crate::icon!("info", 18.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.help = !s.help;
                            cx.notify();
                        })),
                )
            })
            .when(self.page != Page::Search, |bar| {
                bar.child(
                    action(
                        "source",
                        self.page.source_name(self.editor.kind),
                        self.editor.source.is_some(),
                    )
                    .child(if self.page == Page::Plugins {
                        crate::icon!("folder-open", 19.)
                    } else {
                        crate::icon!("code-xml", 19.)
                    })
                    .on_click(cx.listener(|s, _, w, cx| s.toggle_source(w, cx))),
                )
            });
        let title =
            toolbar::window_buttons(title, w, cx, cx.listener(|s, _, w, cx| s.close(w, cx)));
        let sidebar = div()
            .w(px(
                if w.viewport_size().width < px(CATALOG.sidebar.compact_below) {
                    CATALOG.sidebar.compact_width
                } else {
                    CATALOG.sidebar.width
                        + f32::from(cx.global::<Preferences>().ui_size.saturating_sub(16)) * 9.
                },
            ))
            .flex_none()
            .h_full()
            .bg(rgb(ui.field))
            .flex()
            .flex_col()
            .px_1()
            .py_4()
            .gap_1()
            .text_size(crate::theme::ui_text(cx))
            .when(self.editor.source.is_none(), |nav| {
                nav.child(self.search_box(cx))
            });
        let mut nav = div()
            .id("settings-sections")
            .role(Role::TabList)
            .aria_label(tr("Settings"))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.sections)
            .gap(px(2.));
        let hits = self.hits(cx);
        let filtering = self.filtering(cx);
        for (i, spec) in CATALOG.pages.iter().enumerate() {
            let page = spec.id;
            let count = hits.iter().filter(|h| h.page == page).count();
            if filtering && count == 0 {
                continue;
            }
            let label = tr(page.label());
            let icon = page.icon();
            let active = !filtering && self.page == page && self.editor.source.is_none();
            nav = nav.child(
                div()
                    .id(("section", i))
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(active)
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .h(px(35.))
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(rgb(ui.muted))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .when(active, |s| {
                        s.bg(rgb(ui.selected))
                            .text_color(rgb(ui.link))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(icon.flex_none())
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .when(filtering, |d| d.child(count.to_string()))
                    .tooltip(toolbar::tip(match i {
                        0..=9 => format!(
                            "{label}    {}",
                            keys::label(&format!("Ctrl+{}", (i + 1) % 10))
                        ),
                        _ => label.to_owned(),
                    }))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |s, _, w, cx| s.select(page, w, cx))),
            );
        }
        let bar = crate::scrollbar::vertical(&self.sections, cx);
        let sidebar = sidebar.child(nav).children(bar).child(
            div().flex().flex_none().justify_center().child(
                super::preferences::button(cx, ui, tr("Reset all"))
                    .tooltip(toolbar::tip(shortcut("Alt+Shift+R")))
                    .on_click(cx.listener(|s, _, w, cx| s.ask_reset(w, cx))),
            ),
        );
        let card = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .p_5()
            .gap_3();
        let stops = !filtering
            && self.editor.source.is_none()
            && matches!(self.page, Page::Acp | Page::Search | Page::Plugins);
        set_reach(stops.then(|| ring_color(cx)));
        let content = if self.editor.source.is_some() {
            self.editor.source_card(self.page, card, cx)
        } else if filtering {
            self.results(card, hits, cx)
        } else {
            let header = (self.page == Page::About).then(|| {
                let rect = super::layout::Rect::from_window(w.viewport_size());
                let panel = crate::theme::Color(ui.panel);
                let logo = self.wordmark.welcome(rect, panel, w, cx, None);
                logo.h_auto().py_8()
            });
            let section = self.page.section();
            let card = card.when(self.help && section.editor().is_some(), |card| {
                let id = section.fields().next().unwrap().0;
                card.child(
                    super::preferences::help_text(cx, ui)
                        .child(crate::speech::text(tr(&id.spec().description))),
                )
            });
            match section.editor() {
                Some(Widget::Indexes) => self.indexes.render(card, cx),
                Some(Widget::Hosts) => self.hosts.render(card, self.launchers.is_some(), cx),
                Some(Widget::Shortcuts) => self.render_shortcuts(card, cx),
                Some(Widget::Plugins) => match &self.plugins {
                    Some(p) => p.render(card, cx),
                    None => card.child(crate::speech::text(tr("Loading…"))),
                },
                _ => self.editor.render(card, self.page, self.help, header, cx),
            }
        };
        set_reach(None);
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(sidebar)
            .child(content);
        Self::edges(root.child(title).child(body), w, cx)
            .when_some(self.theme_dialog(cx), |root, dialog| {
                root.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(gpui::deferred(dialog).priority(3)),
                )
            })
            .children(self.dialog.clone())
    }
}
