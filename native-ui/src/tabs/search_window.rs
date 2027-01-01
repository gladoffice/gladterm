//! One movable search window per workspace. Terminals stay usable beside it.
//! It reads sessions and never attaches or takes control of one.
pub(super) mod memory;
use super::{
    Tabs,
    child_window::{self, ChildWindow},
    find::Find,
    input_menu::{Host as _, InputMenu},
    palette::{Bindings, Palette},
    project, toolbar,
};
use crate::{
    chat_view::{Draft, TextEdit},
    i18n::tr,
    platform::{input::types_character, shortcuts::match_step, window::TitleDrag},
    theme::Theme,
};
use gladterm_control::Action as Cmd;
use gpui::{
    AnyWindowHandle, App, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, Modifiers,
    MouseButton, PlatformInput, Role, Subscription, Task, Window, WindowHandle, div, prelude::*,
    px, rgb,
};
use memory::Memory;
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

#[derive(Clone)]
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
    View(String, Option<PathBuf>),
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
    choice: Option<(Choice, Option<Target>, Task<()>)>,
}

/// A pane, the service and session of its terminal, the view of a picture and
/// the tool that would close.
type Target = (
    u64,
    Option<(String, u64)>,
    Option<gpui::EntityId>,
    Option<super::docks::Item>,
);

/// Whether a command means the pane that was active when the user chose it.
fn is_for_pane(choice: &Choice) -> bool {
    matches!(choice, Choice::Command(cmd) if cmd.is_grid()
        || matches!(cmd.spec().group, "Tabs" | "Panes")
            && !matches!(cmd, Cmd::NewTab | Cmd::ReopenTab)
        || matches!(cmd, Cmd::ScreenshotAll | Cmd::Reconnect | Cmd::AcpChat | Cmd::ConnectionLog
            | Cmd::PreviousUserMessage | Cmd::NextUserMessage))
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
    keys: Vec<KeyDownEvent>,
}

pub(super) enum Section {
    Find(Box<Find>),
    Project(Box<project::Search>),
    Commands(Box<Palette>),
}

/// A field with a clear button that starts with the remembered text.
pub(super) fn search_field(
    label: &'static str,
    placeholder: &str,
    text: &str,
    cx: &mut Context<SearchWindow>,
) -> Entity<Draft> {
    cx.new(|cx| {
        let mut field = Draft::field(label, placeholder, cx).localized().clearable();
        if !text.is_empty() {
            field.set_text(text.to_owned(), cx);
        }
        field
    })
}

impl Section {
    fn new(
        request: Option<Request>,
        saved: &Memory,
        main: WindowHandle<Tabs>,
        cx: &mut Context<SearchWindow>,
    ) -> Self {
        let Ok(tabs) = main.entity(cx) else {
            // Help needs nothing from a main window that just closed.
            return Self::Commands(Box::new(Palette::new(Cmd::Help, "", main, cx)));
        };
        let project = |mode, related, saved, cx: &mut Context<SearchWindow>| {
            Self::Project(Box::new(project::Search::new(
                mode, related, saved, &tabs, cx,
            )))
        };
        match request {
            Some(Request::Section(Cmd::Search)) => {
                Self::Find(Box::new(Find::new(&saved.terminal, &tabs, cx)))
            }
            Some(Request::Terminal) => {
                let mut saved = saved.terminal.clone();
                saved.all = false;
                Self::Find(Box::new(Find::new(&saved, &tabs, cx)))
            }
            Some(Request::Section(Cmd::FileSearch)) => {
                project(Cmd::FileSearch, None, &saved.files, cx)
            }
            Some(Request::Section(Cmd::HistorySearch)) => {
                project(Cmd::HistorySearch, None, &saved.conversations, cx)
            }
            // An old query or filter would hide parts of the conversation.
            Some(Request::Conversation) => {
                let saved = saved.conversations.unfiltered();
                project(Cmd::HistorySearch, None, &saved, cx)
            }
            Some(Request::Related(path)) => {
                project(Cmd::HistorySearch, Some(path), &Default::default(), cx)
            }
            Some(Request::Section(Cmd::Palette)) => {
                // Enter runs the first match, so an old text never waits here.
                Self::Commands(Box::new(Palette::new(Cmd::Palette, "", main, cx)))
            }
            _ => {
                let query = &saved.help.query;
                Self::Commands(Box::new(Palette::new(Cmd::Help, query, main, cx)))
            }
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
            _ => self.fields().first().copied().filter(|_| self.searchable()),
        }
    }

    /// The conversations about one file have no text to type.
    fn searchable(&self) -> bool {
        !matches!(self, Self::Project(p) if p.anchored())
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
    /// A copy, see `child_window`.
    pub(super) keys: Rc<Bindings>,
    pub(super) section: Section,
    /// The memory when the section opened, with what changed here since then.
    shown: Memory,
    /// What was typed in this window to find, for the next section. Without it
    /// every section shows its own last text.
    query: Option<String>,
    /// What the section was opened for.
    request: Option<Request>,
    /// The section opened before the memory was read, and nobody chose anything
    /// in it since.
    late: bool,
    /// The text that the section started with.
    given: String,
    /// The last key or click went to a result. The field keeps the keyboard
    /// and may still show selected text.
    pub(super) on_results: bool,
    pub(super) focus: FocusHandle,
    pub(super) input_menu: Option<Box<InputMenu>>,
    pub(super) dialog: Option<Entity<super::dialog::Dialog>>,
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
                previous: crate::button::keyboard(w, cx),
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
        // The file is usually read before the window exists.
        memory::prepare(cx);
        let keys = self.keys.clone();
        let options = child_window::options([880., 640.], [30., 14.], [680., 360.], w, cx);
        let window = cx.open_window(options, move |w, cx| {
            cx.new(|cx| {
                SearchWindow::watch_focus(w, cx);
                SearchWindow::new(main, keys, w, cx)
            })
        });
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
    pub(super) fn forward_key(
        &mut self,
        e: &KeyDownEvent,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(typing) = &mut self.search.typing else {
            return false;
        };
        let k = &e.keystroke;
        let once = !types_character(e, cx) && !k.modifiers.is_subset_of(&Modifiers::shift())
            || matches!(k.key.as_str(), "enter" | "escape");
        if e.is_held && once {
            return true;
        }
        let first = typing.keys.is_empty();
        typing.keys.push(KeyDownEvent {
            is_held: false,
            ..e.clone()
        });
        if let Some(window) = self.search.window.filter(|_| first) {
            type_next(w.window_handle().downcast().unwrap(), window, cx);
        }
        true
    }

    fn run_when_active(&mut self, choice: Choice, w: &mut Window, cx: &mut Context<Self>) {
        // Enter can still be held when the keyboard arrives here.
        self.swallow_held = true;
        w.activate_window();
        self.stop_typing(w, cx);
        let active = w.is_window_active();
        // Some desktops refuse to move the keyboard. The choice still counts.
        let fallback = cx.spawn_in(w, async move |this, cx| {
            async_io::Timer::after(Duration::from_millis(500)).await;
            let _ = this.update_in(cx, |tabs, w, cx| tabs.run_choice(w, cx));
        });
        let target = self.chosen_target(&choice, w, cx);
        self.search.choice = Some((choice, target, fallback));
        if active {
            self.run_choice(w, cx);
        }
    }

    fn chosen_target(&self, choice: &Choice, w: &Window, cx: &App) -> Option<Target> {
        if !is_for_pane(choice) {
            return None;
        }
        let pane = self.groups.get(self.group)?.selected;
        let page = self.pages.iter().find(|(key, _)| *key == pane);
        let terminal = page.map(|(_, page)| {
            let view = &page.read(cx).view;
            (view.instance.clone(), view.id)
        });
        // This one follows the keyboard into Files and other docks.
        let view =
            matches!(choice, Choice::Command(Cmd::ScreenshotAll)).then(|| self.current_view(w, cx));
        // So do these.
        let tool = matches!(choice, Choice::Command(Cmd::ClosePane | Cmd::Detach))
            .then(|| self.focused_tool(w, cx));
        Some((pane, terminal, view.flatten(), tool.flatten()))
    }

    pub(super) fn run_choice(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((choice, target, _)) = self.search.choice.take() else {
            return;
        };
        if self.blocked(cx).is_some() {
            return;
        }
        if self.chosen_target(&choice, w, cx) != target {
            let message = tr("Another pane is active now. Choose the command again.");
            return self.show_message(message.into(), cx);
        }
        match choice {
            Choice::Command(cmd) => self.command(cmd, w, cx),
            Choice::View(name, path) => self.open_plugin_view(name, path, w, cx),
            Choice::Agent(reader) => self.launch_at(Some(&reader), None, w, cx),
        }
    }
}

/// Type the keys that wait into the search window before it has the keyboard. The
/// list follows each text before the next key, so Enter runs what it should.
fn type_next(main: WindowHandle<Tabs>, window: WindowHandle<SearchWindow>, cx: &mut App) {
    cx.defer(move |cx| {
        let next = main.update(cx, |tabs, _, _| {
            let keys = &mut tabs.search.typing.as_mut()?.keys;
            (!keys.is_empty()).then(|| keys.remove(0))
        });
        if let Ok(Some(key)) = next {
            type_key(window, key, cx);
            type_next(main, window, cx);
        }
    });
}

/// The text of a key that no shortcut has used. Some keyboards need Ctrl+Alt or
/// Option for a character.
fn typed(e: &KeyDownEvent, character: bool) -> Option<&str> {
    let text = e.keystroke.key_char.as_deref()?;
    ((character || e.keystroke.modifiers.is_subset_of(&Modifiers::shift()))
        && !text.contains(char::is_control))
    .then_some(text)
}

fn type_key(window: WindowHandle<SearchWindow>, mut e: KeyDownEvent, cx: &mut App) {
    // The root view must stay free for its own key handlers.
    let _ = AnyWindowHandle::from(window).update(cx, |root, w, cx| {
        e.keystroke = e.keystroke.with_simulated_ime();
        if !w
            .dispatch_event(PlatformInput::KeyDown(e.clone()), cx)
            .propagate
        {
            return;
        }
        let Ok(root) = root.downcast::<SearchWindow>() else {
            return;
        };
        if let Some(text) = typed(&e, types_character(&e, cx)) {
            let field = root
                .read(cx)
                .section
                .fields()
                .into_iter()
                .find(|field| field.read(cx).focus.is_focused(w))
                .cloned();
            if let Some(field) = field {
                field.update(cx, |field, cx| field.insert(text, cx));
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
        cx.observe_self(|search, cx| {
            search.mark(cx);
            search.follow_waiting(cx);
            search.note(cx);
        })
        .detach();
        cx.on_release(|search, cx| {
            search.note(cx);
            memory::flush(cx);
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
        let (current, own) = Self::scope(request.as_ref());
        let shown = memory::get(cx);
        let mut search = Self {
            main,
            keys,
            section: Section::new(request.clone(), &shown, main, cx),
            shown,
            focus: cx.focus_handle(),
            query: None,
            given: String::new(),
            request,
            late: false,
            on_results: false,
            input_menu: None,
            dialog: None,
            drag: TitleDrag::Idle,
            placing: None,
        };
        search.begin(current, own, cx);
        search.expect(cx);
        search.carry(w, cx);
        if let Some(then) = then {
            then(&mut search, w, cx);
        }
        w.activate_window();
        type_next(main, handle, cx);
        search
    }

    pub(super) fn open(&mut self, request: Request, w: &mut Window, cx: &mut Context<Self>) {
        if self.section.busy(cx) {
            return;
        }
        self.note(cx);
        if let Some(input) = self.section.searched() {
            let text = input.read(cx).text();
            if text != self.given {
                self.query = Some(text.to_owned()).filter(|text| !text.is_empty());
                self.given = text.to_owned();
            }
        }
        if let Request::Section(mode) = request {
            // The conversations about one file are not the whole section.
            let related = matches!(&self.section, Section::Project(p) if p.anchored());
            if self.section.mode() == Some(mode) && !related {
                return;
            }
        }
        if matches!(request, Request::Terminal)
            && let Section::Find(f) = &mut self.section
        {
            f.search_current(cx);
            self.borrow(cx);
            return self.present(w, cx);
        }
        let conversations = matches!(&self.section, Section::Project(p)
            if p.action() == Cmd::HistorySearch && !p.anchored());
        if conversations && matches!(request, Request::Conversation) {
            let page = self.active_chat(cx).map(|(page, _)| page.entity_id());
            if let Section::Project(p) = &mut self.section {
                // Asking again for the same conversation keeps the query.
                if page.is_some_and(|page| p.follows(page)) {
                    p.clear_filters(cx);
                } else {
                    p.start_over(cx);
                }
            }
            self.search_current(cx);
            self.borrow(cx);
            return self.present(w, cx);
        }
        self.show(request, w, cx);
    }

    /// Start a section with its last inputs and the text typed in this window.
    fn show(&mut self, request: Request, w: &mut Window, cx: &mut Context<Self>) {
        let (current, own) = Self::scope(Some(&request));
        self.shown = memory::get(cx);
        let mut saved = self.shown.clone();
        if let Some(query) = &self.query {
            for field in [
                &mut saved.terminal.query,
                &mut saved.files.query,
                &mut saved.conversations.query,
            ] {
                field.clone_from(query);
            }
        }
        self.request = Some(request.clone());
        self.section = Section::new(Some(request), &saved, self.main, cx);
        self.begin(current, own, cx);
        self.expect(cx);
        self.carry(w, cx);
    }

    /// Whether a request is about the conversation in Chat, and whether it
    /// brings its own scope instead of the remembered one.
    fn scope(request: Option<&Request>) -> (bool, bool) {
        (
            matches!(request, Some(Request::Conversation)),
            !matches!(request, Some(Request::Section(_))),
        )
    }

    /// Finish what a new section cannot read by itself.
    fn begin(&mut self, current: bool, own: bool, cx: &mut Context<Self>) {
        let again = !own
            && self.shown.conversations.current
            && self.section.mode() == Some(Cmd::HistorySearch);
        if (current || again) && self.active_chat(cx).is_some() {
            self.search_current(cx);
        } else if again && let Section::Project(p) = &mut self.section {
            p.miss_current();
        }
        self.follow_waiting(cx);
        if own {
            self.borrow(cx);
        }
    }

    /// Start again after the memory was reset.
    fn forget(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.query = None;
        match self.section.mode() {
            Some(mode) if !self.section.busy(cx) && self.section.searchable() => {
                self.show(Request::Section(mode), w, cx);
            }
            // Later changes still count.
            _ => self.borrow(cx),
        }
    }

    /// Select the text in the field. Typing replaces it.
    fn carry(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.present(w, cx);
        if self.section.searchable() {
            let input = self.section.fields()[0].clone();
            self.given = input.read(cx).text().to_owned();
            input.update(cx, |input, cx| input.edit(TextEdit::SelectAll, w, cx));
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
        child_window::close(self.main, w, cx);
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
        let _ = self
            .main
            .update(cx, |tabs, w, cx| tabs.run_when_active(choice, w, cx));
        child_window::leave(self.main, w, cx);
    }

    fn pages(&self, cx: &App) -> Vec<Entity<crate::Client>> {
        self.main.read(cx).map_or_else(
            |_| Vec::new(),
            |tabs| tabs.pages.iter().map(|(_, page)| page.clone()).collect(),
        )
    }

    /// Highlight the matches in every terminal being searched.
    fn mark(&mut self, cx: &mut Context<Self>) {
        let texts = match &self.section {
            Section::Find(f) => f.texts(),
            _ => Default::default(),
        };
        for page in self.pages(cx) {
            let matches = match &mut self.section {
                Section::Find(f) => f.highlight(page.read(cx), &texts),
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
        if self.dialog.is_some() {
            return;
        }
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

    fn bar(&self, w: &Window, cx: &Context<Self>) -> gpui::Stateful<Div> {
        let theme = Theme::get(cx);
        let ui = theme.ui_on(theme.toolbar);
        let current = self.section.mode();
        let bar = Self::title_bar(cx).gap_2().child(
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
        let theme = Theme::get(cx);
        let ui = theme.ui_on(theme.toolbar);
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

impl ChildWindow for SearchWindow {
    fn drag(&mut self) -> &mut TitleDrag {
        &mut self.drag
    }
}

impl Render for SearchWindow {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::speech::listen(w);
        let root = Self::root(&self.focus, cx).line_height(px(22.));
        let root = self
            .with_input_menu(root, cx)
            // Screen readers need a node for the focus of the window.
            .id("search-window")
            .role(gpui::Role::Group)
            .capture_key_down(cx.listener(Self::key))
            .capture_any_mouse_down(cx.listener(|s, _, _, _| s.on_results = false));
        let root = self.follow_drag(root, w, cx);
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
        Self::edges(root.child(self.bar(w, cx)).child(content), w, cx).children(self.dialog.clone())
    }
}

#[test]
fn commands_for_a_pane_never_follow_the_focus() {
    let bound = |cmd| is_for_pane(&Choice::Command(cmd));
    for cmd in [
        Cmd::ClearScrollback,
        Cmd::Paste,
        Cmd::ClosePane,
        Cmd::CloseTab,
        Cmd::ScreenshotAll,
        Cmd::Reconnect,
        Cmd::AcpChat,
        Cmd::NextUserMessage,
    ] {
        assert!(bound(cmd), "{cmd:?}");
    }
    for cmd in [
        Cmd::NewTab,
        Cmd::Settings,
        Cmd::NewWindow,
        Cmd::Files,
        Cmd::PickColor,
    ] {
        assert!(!bound(cmd), "{cmd:?}");
    }
}

#[test]
fn a_character_of_alt_gr_is_typed_and_a_shortcut_is_not() {
    use gpui::Keystroke;
    let key = |modifiers, text: &str| KeyDownEvent {
        keystroke: Keystroke {
            modifiers,
            key: "7".into(),
            key_char: Some(text.into()),
        },
        is_held: false,
        prefer_character_input: true,
    };
    let alt_gr = Modifiers {
        control: true,
        alt: true,
        ..Default::default()
    };
    assert_eq!(typed(&key(alt_gr, "{"), true), Some("{"));
    assert_eq!(typed(&key(alt_gr, "7"), false), None);
    assert_eq!(typed(&key(Modifiers::shift(), "/"), false), Some("/"));
    assert_eq!(typed(&key(Modifiers::default(), "\r"), false), None);
}
