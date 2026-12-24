//! One movable search window per workspace. Terminals stay usable beside it.
//! It reads sessions and never attaches or takes control of one.
use super::{
    Tabs,
    find::Find,
    input_menu::{Host as _, InputMenu},
    palette::{Bindings, Palette},
    project,
    settings_window::centered,
    toolbar,
};
use crate::{
    chat_view::{Draft, TextEdit},
    i18n::tr,
    platform::{
        shortcuts::match_step,
        window::{TitleDrag, with_own_title_bar},
    },
    theme::{Preferences, Theme, ui_text},
};
use gladterm_control::Action as Cmd;
use gpui::{
    AnyWindowHandle, App, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, Keystroke,
    Modifiers, MouseButton, PlatformInput, Role, Subscription, Task, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, prelude::*, px, rgb, size,
};
use std::{path::PathBuf, rc::Rc, time::Duration};

pub(super) const SECTIONS: [(Cmd, &str); 5] = [
    (Cmd::Search, "Terminal"),
    (Cmd::FileSearch, "File"),
    (Cmd::HistorySearch, "AI conversations"),
    (Cmd::Palette, "Commands"),
    (Cmd::Help, "Help"),
];

pub(super) fn section_command(cmd: Cmd) -> bool {
    SECTIONS.iter().any(|&(section, _)| section == cmd)
}

pub(super) enum Request {
    Section(Cmd),
    /// The active terminal.
    Terminal,
    /// The conversation in the active Chat.
    Conversation,
    Related(PathBuf),
}

/// Runs in the main window after this one closes.
pub(super) enum Choice {
    Command(Cmd),
    View(String, PathBuf),
    /// An entry of the New menu.
    Agent(String),
}

/// Runs in the search window once it shows what was asked for.
type Then = Box<dyn FnOnce(&mut SearchWindow, &mut Window, &mut Context<SearchWindow>)>;

/// What the main window knows about its search window.
#[derive(Default)]
pub(super) struct Link {
    window: Option<WindowHandle<SearchWindow>>,
    /// What to show once the new window exists.
    request: Option<Request>,
    then: Option<Then>,
    typing: Option<Typing>,
    /// Pasting on Wayland needs the keyboard, so a choice waits for it.
    choice: Option<(Choice, Task<()>)>,
}

impl Link {
    pub(super) fn window(&self) -> Option<WindowHandle<SearchWindow>> {
        self.window
    }

    pub(super) fn typing(&self) -> bool {
        self.typing.is_some()
    }

    pub(super) fn cancel_typing(&mut self) {
        self.typing = None;
    }
}

/// Keys can arrive here until the window system moves the keyboard. They
/// belong to the query and must never reach a program.
struct Typing {
    previous: Option<FocusHandle>,
    keys: Vec<Keystroke>,
}

pub(super) enum Section {
    Find(Box<Find>),
    Project(Box<project::Search>),
    Commands(Box<Palette>),
}

impl Section {
    fn new(
        request: Option<Request>,
        main: WindowHandle<Tabs>,
        cx: &mut Context<SearchWindow>,
    ) -> Self {
        match (request, main.entity(cx)) {
            (Some(Request::Section(Cmd::Palette)), _) => {
                Self::Commands(Box::new(Palette::new(Cmd::Palette, main, cx)))
            }
            (Some(Request::Section(Cmd::Search) | Request::Terminal), Ok(tabs)) => {
                Self::Find(Box::new(Find::new(&tabs, cx)))
            }
            (Some(Request::Section(mode @ (Cmd::FileSearch | Cmd::HistorySearch))), Ok(tabs)) => {
                Self::Project(Box::new(project::Search::new(mode, None, &tabs, cx)))
            }
            (Some(Request::Conversation), Ok(tabs)) => Self::Project(Box::new(
                project::Search::new(Cmd::HistorySearch, None, &tabs, cx),
            )),
            (Some(Request::Related(path)), Ok(tabs)) => Self::Project(Box::new(
                project::Search::new(Cmd::HistorySearch, Some(path), &tabs, cx),
            )),
            // Help also needs nothing from a main window that just closed.
            _ => Self::Commands(Box::new(Palette::new(Cmd::Help, main, cx))),
        }
    }

    /// The place in the Ctrl+Tab cycle. A review is not part of it.
    fn mode(&self) -> Option<Cmd> {
        match self {
            Self::Find(_) => Some(Cmd::Search),
            Self::Project(p) => p.can_switch().then(|| p.action()),
            Self::Commands(p) => Some(p.mode),
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Find(_) => "GladTerm · Find",
            Self::Project(p) => p.title(),
            Self::Commands(p) => p.title(),
        }
    }

    fn count(&self, short: bool) -> String {
        match self {
            Self::Find(f) => f.count(short),
            Self::Project(p) => p.count(),
            Self::Commands(_) => String::new(),
        }
    }

    fn fields(&self) -> Vec<&Entity<Draft>> {
        match self {
            Self::Find(f) => vec![&f.input],
            Self::Project(p) => p.fields().into(),
            Self::Commands(p) => vec![&p.input],
        }
    }

    /// The field for text to find, as opposed to a command or a help topic.
    fn searched(&self) -> Option<&Entity<Draft>> {
        match self {
            Self::Commands(_) => None,
            Self::Project(p) if p.anchored() => None,
            _ => self.fields().first().copied(),
        }
    }

    /// Something here would be lost or left half done by showing another section.
    fn busy(&self, cx: &App) -> bool {
        self.fields().iter().any(|field| field.read(cx).composing())
            || matches!(self, Self::Project(p) if !p.can_switch())
    }

    pub(super) fn saving(&self) -> bool {
        matches!(self, Self::Project(p) if p.saving())
    }
}

pub(super) struct SearchWindow {
    pub(super) main: WindowHandle<Tabs>,
    /// A copy, because GPUI runs a view's callbacks in the window that drew it
    /// last. Drawing this window must not read `Tabs` or its panes.
    pub(super) keys: Rc<Bindings>,
    pub(super) section: Section,
    /// What was searched last, for the next section.
    query: String,
    /// The last key or click went to a result. The field keeps the keyboard
    /// and may still show selected text.
    pub(super) on_results: bool,
    pub(super) focus: FocusHandle,
    pub(super) input_menu: Option<Box<InputMenu>>,
    drag: TitleDrag,
    /// Waits for the frame that tells where the selected match is.
    placing: Option<Subscription>,
}

impl Tabs {
    /// Why this window cannot act on behalf of another one right now.
    pub(super) fn blocked(&self, cx: &App) -> Option<&'static str> {
        if self.tool_composing(cx)
            || self
                .active_page()
                .is_some_and(|(_, page)| page.read(cx).composing(cx))
        {
            return Some(crate::COMPOSING);
        }
        (self.panel.is_some() || self.dialog.is_some())
            .then_some("Finish the current operation in the main window first.")
    }

    pub(super) fn open_search(&mut self, request: Request, w: &mut Window, cx: &mut Context<Self>) {
        self.close_launcher(w, cx);
        self.dismiss_menu(w, cx);
        cx.notify();
        if w.is_window_active() && self.search.typing.is_none() {
            self.search.typing = Some(Typing {
                previous: w.focused(cx),
                keys: Vec::new(),
            });
            w.focus(&self.panel_focus, cx);
        }
        if let Some(window) = self.search.window {
            cx.defer(move |cx| {
                let _ = window.update(cx, |search, w, cx| {
                    search.open(request, w, cx);
                    w.activate_window();
                });
            });
            return;
        }
        if self.search.request.replace(request).is_some() {
            return; // The window is on its way and shows the latest request.
        }
        let main = w.window_handle().downcast::<Tabs>().unwrap();
        let keys = self.keys.clone();
        let extra = f32::from(cx.global::<Preferences>().ui_size.saturating_sub(16));
        let desired = size(px(880. + 30. * extra), px(640. + 14. * extra));
        let bounds = centered(desired, w, cx);
        let window = cx.open_window(
            with_own_title_bar(WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                app_id: gladterm_control::app_id().ok().map(Into::into),
                window_min_size: Some(size(px(680.), px(360.))),
                kind: WindowKind::Floating,
                ..Default::default()
            }),
            move |w, cx| cx.new(|cx| SearchWindow::new(main, keys, w, cx)),
        );
        cx.spawn_in(w, async move |this, cx| {
            if let Err(error) = window.await {
                eprintln!("Cannot open the search window. {error:#}");
                let _ = this.update_in(cx, |tabs, w, cx| tabs.search_closed(w, cx));
            }
        })
        .detach();
    }

    /// Open the search window for a command. Only a new window or `focus` takes
    /// the keyboard. `then` is dropped if the window has unfinished work.
    pub(super) fn show_search(
        &mut self,
        request: Request,
        focus: bool,
        then: Then,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(window) = self.search.window else {
            self.search.then = Some(then);
            return self.open_search(request, w, cx);
        };
        cx.defer(move |cx| {
            let _ = window.update(cx, |search, w, cx| {
                if search.section.busy(cx) {
                    return;
                }
                search.open(request, w, cx);
                then(search, w, cx);
                if focus {
                    w.activate_window();
                }
            });
        });
    }

    /// Like `search_saving`, without bringing the window to the front.
    pub(super) fn replacing(&self, cx: &App) -> bool {
        let search = self.search.window.and_then(|window| window.read(cx).ok());
        search.is_some_and(|search| search.section.saving())
    }

    /// Show a replacement that is still being saved instead of cutting it off.
    pub(super) fn search_saving(&self, cx: &mut Context<Self>) -> bool {
        self.search.window.is_some_and(|window| {
            window
                .update(cx, |search, w, _| {
                    let saving = search.section.saving();
                    if saving {
                        w.activate_window();
                    }
                    saving
                })
                .unwrap_or(false)
        })
    }

    fn search_closed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.stop_typing(w, cx);
        crate::history::stop_indexing();
        self.search.window = None;
        self.search.request = None;
        self.search.then = None;
    }

    pub(super) fn stop_typing(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(typing) = self.search.typing.take() else {
            return;
        };
        if self.panel_focus.is_focused(w)
            && let Some(previous) = typing.previous
        {
            w.focus(&previous, cx);
        }
        cx.notify();
    }

    /// Pass a key on to the search window that is about to take the keyboard.
    pub(super) fn forward_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(typing) = &mut self.search.typing else {
            return false;
        };
        let k = &e.keystroke;
        let once = !k.modifiers.is_subset_of(&Modifiers::shift())
            || matches!(k.key.as_str(), "enter" | "escape");
        if e.is_held && once {
            return true;
        }
        match self.search.window {
            Some(window) => {
                let k = k.clone();
                cx.defer(move |cx| type_key(window, k, cx));
            }
            None => typing.keys.push(k.clone()),
        }
        true
    }

    fn run_when_active(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        w.activate_window();
        self.stop_typing(w, cx);
        let active = w.is_window_active();
        // Some desktops refuse to move the keyboard. The choice still counts.
        let fallback = cx.spawn_in(w, async move |this, cx| {
            async_io::Timer::after(Duration::from_millis(500)).await;
            let _ = this.update_in(cx, |tabs, w, cx| tabs.run_choice(w, cx));
        });
        self.search.choice = Some((choice, fallback));
        if active {
            self.run_choice(w, cx);
        }
    }

    pub(super) fn run_choice(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((choice, _)) = self.search.choice.take() else {
            return;
        };
        if self.blocked(cx).is_some() {
            return;
        }
        match choice {
            Choice::Command(cmd) => self.command(cmd, w, cx),
            Choice::View(name, path) => self.open_plugin_view(name, path, w, cx),
            Choice::Agent(reader) => self.launch_at(Some(&reader), None, w, cx),
        }
    }
}

/// Type into the search window before it has the keyboard.
fn type_key(window: WindowHandle<SearchWindow>, k: Keystroke, cx: &mut App) {
    // The root view must stay free for its own key handlers.
    let _ = AnyWindowHandle::from(window).update(cx, |root, w, cx| {
        let k = k.with_simulated_ime();
        let event = PlatformInput::KeyDown(KeyDownEvent {
            keystroke: k.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        if !w.dispatch_event(event, cx).propagate {
            return;
        }
        let Ok(root) = root.downcast::<SearchWindow>() else {
            return;
        };
        if let Some(text) = k.key_char
            && k.modifiers.is_subset_of(&Modifiers::shift())
            && !text.contains(char::is_control)
        {
            let field = root
                .read(cx)
                .section
                .fields()
                .into_iter()
                .find(|field| field.read(cx).focus.is_focused(w))
                .cloned();
            if let Some(field) = field {
                field.update(cx, |field, cx| field.insert(&text, cx));
            }
        }
    });
}

impl SearchWindow {
    fn new(
        main: WindowHandle<Tabs>,
        keys: Rc<Bindings>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let handle = w.window_handle().downcast::<Self>().unwrap();
        let (request, then) = main
            .update(cx, |tabs, _, _| {
                tabs.search.window = Some(handle);
                (tabs.search.request.take(), tabs.search.then.take())
            })
            .unwrap_or_default();
        if let Ok(tabs) = main.entity(cx) {
            cx.observe(&tabs, |search, tabs, cx| search.main_changed(&tabs, cx))
                .detach();
            cx.observe_release_in(&tabs, w, |_, _, w, _| w.remove_window())
                .detach();
        } else {
            w.remove_window();
        }
        // Every change here can change what the terminals highlight.
        cx.observe_self(|search, cx| search.mark(cx)).detach();
        cx.on_release(|search, cx| {
            for page in search.pages(cx) {
                page.update(cx, |page, cx| page.highlight(None, cx));
            }
            let _ = search
                .main
                .update(cx, |tabs, w, cx| tabs.search_closed(w, cx));
        })
        .detach();
        let search = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            search
                .read_with(cx, |search, _| !search.section.saving())
                .unwrap_or(true)
        });
        let current = matches!(request, Some(Request::Conversation));
        let mut search = Self {
            main,
            keys,
            section: Section::new(request, main, cx),
            focus: cx.focus_handle(),
            query: String::new(),
            on_results: false,
            input_menu: None,
            drag: TitleDrag::Idle,
            placing: None,
        };
        if current {
            search.search_current(cx);
        }
        search.present(w, cx);
        if let Some(then) = then {
            then(&mut search, w, cx);
        }
        w.activate_window();
        cx.defer(move |cx| {
            let keys = main
                .update(cx, |tabs, _, _| {
                    let typing = tabs.search.typing.as_mut()?;
                    Some(std::mem::take(&mut typing.keys))
                })
                .ok()
                .flatten();
            for key in keys.into_iter().flatten() {
                type_key(handle, key, cx);
            }
        });
        search
    }

    pub(super) fn open(&mut self, request: Request, w: &mut Window, cx: &mut Context<Self>) {
        if self.section.busy(cx) {
            return;
        }
        if let Some(input) = self.section.searched() {
            self.query = input.read(cx).text().to_owned();
        }
        if let Request::Section(mode) = request {
            // The conversations about one file are not the whole section.
            let related = matches!(&self.section, Section::Project(p) if p.anchored());
            if self.section.mode() == Some(mode) && !related {
                return;
            }
            if let Section::Project(p) = &mut self.section
                && matches!(mode, Cmd::FileSearch | Cmd::HistorySearch)
            {
                p.switch(mode, cx);
                return self.carry(w, cx);
            }
        }
        if matches!(request, Request::Terminal)
            && let Section::Find(f) = &mut self.section
        {
            f.search_current(cx);
            return self.present(w, cx);
        }
        let current = matches!(request, Request::Conversation);
        let related = matches!(request, Request::Related(_));
        if !current || !matches!(self.section, Section::Project(_)) {
            self.section = Section::new(Some(request), self.main, cx);
        }
        if current {
            self.search_current(cx);
        }
        if current || related {
            self.present(w, cx);
        } else {
            self.carry(w, cx);
        }
    }

    /// Search for the same text here. Typing replaces it.
    fn carry(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.present(w, cx);
        if let Some(input) = self.section.searched().cloned() {
            let query = self.query.clone();
            input.update(cx, |input, cx| {
                if input.text() != query {
                    input.set_text(query, cx);
                }
                input.edit(TextEdit::SelectAll, w, cx);
            });
        }
    }

    fn present(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.on_results = false;
        self.input_menu = None;
        w.set_window_title(tr(self.section.title()));
        let focus = match &self.section {
            Section::Project(p) if p.anchored() => self.focus.clone(),
            section => section.fields()[0].read(cx).focus.clone(),
        };
        w.focus(&focus, cx);
        cx.notify();
    }

    pub(super) fn close(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.section.saving() {
            return;
        }
        w.remove_window();
        let _ = self.main.update(cx, |_, w, _| w.activate_window());
    }

    pub(super) fn choose(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(choice, Choice::Command(Cmd::Find)) {
            // This window already searches terminals.
            if matches!(self.section, Section::Find(_)) && self.active_chat(cx).is_none() {
                return;
            }
            let _ = self.main.update(cx, |tabs, w, cx| tabs.find(w, cx));
            return;
        }
        w.remove_window();
        let _ = self
            .main
            .update(cx, |tabs, w, cx| tabs.run_when_active(choice, w, cx));
    }

    fn pages(&self, cx: &App) -> Vec<Entity<crate::Client>> {
        self.main.read(cx).map_or_else(
            |_| Vec::new(),
            |tabs| tabs.pages.iter().map(|(_, page)| page.clone()).collect(),
        )
    }

    /// Highlight the matches in every terminal being searched.
    fn mark(&mut self, cx: &mut Context<Self>) {
        for page in self.pages(cx) {
            let matches = match &mut self.section {
                Section::Find(f) => {
                    f.place(page.read(cx));
                    f.highlight(page.read(cx))
                }
                _ => None,
            };
            page.update(cx, |page, cx| page.highlight(matches, cx));
        }
        let page = match &self.section {
            Section::Find(f) => f.unplaced(),
            _ => None,
        }
        .and_then(|id| self.main.read(cx).ok()?.page_of(id, cx).cloned());
        self.placing = page.map(|page| {
            cx.observe(&page, |search, page, cx| {
                if let Section::Find(f) = &mut search.section
                    && f.place(page.read(cx))
                {
                    cx.notify();
                }
            })
        });
    }

    fn main_changed(&mut self, tabs: &Entity<Tabs>, cx: &mut Context<Self>) {
        let keys = &tabs.read(cx).keys;
        if !Rc::ptr_eq(&self.keys, keys) {
            self.keys = keys.clone();
            cx.notify();
        }
        match &mut self.section {
            Section::Find(f) => {
                let views = tabs.read(cx).find_sources(cx);
                f.sync(views, cx);
                // A reconnected terminal starts without highlights.
                self.mark(cx);
            }
            Section::Commands(p) => {
                p.refresh(tabs.read(cx), cx);
                cx.notify();
            }
            Section::Project(_) => {}
        }
    }

    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.section_key(e, w, cx) {
            cx.stop_propagation();
            return;
        }
        let k = &e.keystroke;
        if match_step(k).is_some()
            || k.modifiers == Modifiers::default() && matches!(k.key.as_str(), "up" | "down")
        {
            self.on_results = true;
        } else if k.key != "c" {
            self.on_results = false;
        }
        match self.section {
            Section::Find(_) => self.find_key(e, w, cx),
            Section::Project(_) => self.project_key(e, w, cx),
            Section::Commands(_) => self.palette_key(e, w, cx),
        }
    }

    /// Whether this key copies the selected result. Without Shift, selected
    /// text in a field comes first, unless the user has moved to a result.
    pub(super) fn copies(&self, e: &KeyDownEvent, w: &Window, cx: &App) -> bool {
        let (k, secondary) = (&e.keystroke, Modifiers::secondary_key(cx));
        let read = || matches!(&self.section, Section::Project(p) if p.reading_conversation());
        let selected = |field: &&Entity<Draft>| {
            let field = field.read(cx);
            field.focus.is_focused(w) && field.has_selection()
        };
        k.key == "c"
            && (k.modifiers == secondary | Modifiers::shift()
                || k.modifiers == secondary
                    && (self.on_results || read() || !self.section.fields().iter().any(selected)))
    }

    fn section_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if e.prefer_character_input {
            return false;
        }
        let k = &e.keystroke;
        let reverse = k.modifiers == (Modifiers::control() | Modifiers::shift());
        if k.key == "tab" && (k.modifiers == Modifiers::control() || reverse) {
            let Some(at) = self
                .section
                .mode()
                .and_then(|mode| SECTIONS.iter().position(|&(cmd, _)| cmd == mode))
            else {
                return false;
            };
            if !e.is_held {
                let step = if reverse { SECTIONS.len() - 1 } else { 1 };
                let next = SECTIONS[(at + step) % SECTIONS.len()].0;
                self.open(Request::Section(next), w, cx);
            }
            return true;
        }
        let Some(cmd) = self
            .keys
            .lookup(k)
            .filter(|&cmd| section_command(cmd) || cmd == Cmd::Find)
        else {
            return false;
        };
        if e.is_held {
            return true;
        }
        if cmd == Cmd::Find {
            self.choose(Choice::Command(cmd), w, cx);
        } else {
            self.open(Request::Section(cmd), w, cx);
        }
        true
    }

    fn title_bar(&self, w: &Window, cx: &Context<Self>) -> gpui::Stateful<Div> {
        let theme = *Theme::get(cx);
        let ui = theme.ui();
        let current = self.section.mode();
        let bar = div()
            .h(px(crate::BAR))
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .pl_4()
            .bg(rgb(theme.toolbar.0))
            .text_color(rgb(theme.toolbar.ink(0xd9e2ef)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e, w, cx| s.drag.press(e, w, cx)),
            )
            .child(
                crate::icons::search()
                    .size(px(17.))
                    .flex_none()
                    .text_color(rgb(ui.link)),
            );
        let bar = if let Some(current) = current {
            bar.child(
                div()
                    .id("search-sections")
                    .role(Role::TabList)
                    .aria_label(tr("Search"))
                    .min_w_0()
                    .flex()
                    .gap_1()
                    .children(SECTIONS.map(|(mode, label)| self.tab(mode, label, current, cx))),
            )
        } else {
            bar.child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("File")),
            )
        };
        // The names of the sections need most of a small window.
        let short = w.viewport_size().width < crate::theme::ui_width(cx, 900.);
        let bar = bar.child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_right()
                .text_color(rgb(ui.muted))
                .child(self.section.count(short)),
        );
        toolbar::window_buttons(bar, w, cx, cx.listener(|s, _, w, cx| s.close(w, cx)))
    }

    fn tab(
        &self,
        mode: Cmd,
        label: &'static str,
        current: Cmd,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let active = current == mode;
        let shortcut = self.keys.label(mode);
        div()
            .id(label)
            .role(Role::Tab)
            .aria_label(tr(label))
            .aria_selected(active)
            .min_w_0()
            .px_2()
            .py_1()
            .rounded_md()
            .text_color(rgb(ui.muted))
            .tooltip(toolbar::tip(format!("{}    {shortcut}", tr(label))))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .when(active, |s| {
                s.bg(rgb(ui.selected))
                    .text_color(rgb(ui.link))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when(!active, |s| {
                s.cursor_pointer()
                    .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.open(Request::Section(mode), w, cx);
                    }))
            })
            .child(div().truncate().child(tr(label)))
    }
}

impl Render for SearchWindow {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let root = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .font(crate::fonts::Face::Interface.current(cx))
            .text_size(ui_text(cx))
            .line_height(px(22.))
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.text))
            .track_focus(&self.focus);
        let root = self
            .with_input_menu(root, cx)
            .capture_key_down(cx.listener(Self::key))
            .capture_any_mouse_down(cx.listener(|s, _, _, _| s.on_results = false))
            .on_mouse_move(cx.listener(|s, e, w, _| s.drag.motion(e, w)))
            .capture_any_mouse_up(cx.listener(|s, _, _, _| s.drag = TitleDrag::Idle));
        self.drag.resume(w, cx, |s| &mut s.drag);
        let card = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .p_4()
            .gap_3();
        let content = match &self.section {
            Section::Find(f) => f.render(card, cx),
            Section::Project(p) => p.render(card, cx),
            Section::Commands(p) => self.render_palette(p, card, cx),
        };
        root.child(self.title_bar(w, cx))
            .child(content)
            .children(toolbar::window_edges(w, cx))
            .child(crate::platform::window::hover_end())
    }
}
