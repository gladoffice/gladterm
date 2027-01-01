//! Window commands shared by shortcuts, menus, the palette and local control.
use super::{
    Action, Axis, Client, Close, Group, Mode, Placement, Tabs,
    docks::Item,
    layout::{LEAST, Tile},
    preview::Which,
    search_window::Request,
};
use crate::platform::{
    input::{types_character, types_with_alt_gr},
    shortcuts::{EDITOR, FILES, SESSIONS, listed},
};
use crate::views::{Kind, Mode as LookMode, Views};
use gladterm_control::Action as Cmd;
use gpui::{App, Context, Entity, KeyDownEvent, Keystroke, Modifiers, Window};
use std::collections::HashSet;

/// Programs use scrolling and arrow keys too, and a custom shortcut can be one of
/// theirs. Any other unavailable shortcut explains itself. Terminals drop Shift
/// from Ctrl+Shift+Z, so it would suspend the program.
fn shared(cmd: Cmd, k: &Keystroke) -> bool {
    cmd.is_grid()
        || cmd.is_editor()
        || matches!(
            k.key.as_str(),
            "pageup" | "pagedown" | "left" | "right" | "up" | "down"
        )
        || !k.modifiers.shift
            && k.key != "tab"
            && !matches!(cmd, Cmd::Claude | Cmd::Codex | Cmd::OpenCode)
}

impl Client {
    pub fn shortcut(&self, ev: &KeyDownEvent, w: &Window, cx: &App) -> Option<Action> {
        let k = &ev.keystroke;
        let m = k.modifiers;
        if types_with_alt_gr(ev) {
            return None;
        }
        if !m.control && !m.platform && !m.shift && !m.alt {
            return None;
        }
        let owner = self.tabs.upgrade()?;
        let tabs = owner.read(cx);
        if let Some(i) = tabs.tab_shortcut(k, cx) {
            return Some(tabs.group_action(i));
        }
        let cmd = tabs.keys.lookup(k)?;
        // The composer owns Redo even in a split.
        if k.key == "z"
            && m == Modifiers::secondary_key(cx) | Modifiers::shift()
            && self.conversation.text_focused(w, cx)
        {
            return None;
        }
        (!shared(cmd, k) || tabs.unavailable(cmd, Some(self)).is_none()).then_some(Action::Run(cmd))
    }

    pub fn unavailable(&self, action: &Action, cx: &App) -> Option<&'static str> {
        let Action::Run(cmd) = action else {
            return None;
        };
        self.tabs.upgrade()?.read(cx).unavailable(*cmd, Some(self))
    }
}

impl Action {
    /// Follow a tab to its new position after others closed. False if the tab or
    /// pane that this needs is gone.
    pub fn follow(&mut self, moved: &impl Fn(usize) -> Option<usize>, gone: &HashSet<u64>) -> bool {
        let position = match self {
            Self::RenameTab(i)
            | Self::ColorTab(i, _)
            | Self::DuplicateTab(i)
            | Self::Close(Close::Tab(i) | Close::EndTab(i) | Close::Others(i) | Close::Right(i)) => {
                i
            }
            Self::MoveTab(from, to) => {
                let (Some(new_from), Some(new_to)) = (moved(*from), moved(*to)) else {
                    return false;
                };
                (*from, *to) = (new_from, new_to);
                return true;
            }
            Self::Select(key) | Self::Close(Close::Pane(key) | Close::Detach(key)) => {
                return !gone.contains(key);
            }
            _ => return true,
        };
        let Some(new) = moved(*position) else {
            return false;
        };
        *position = new;
        true
    }

    /// Holding a key may move through tabs and panes or resize one. It must not
    /// open or close several.
    pub fn repeats(&self) -> bool {
        use Cmd::*;
        matches!(
            self,
            Self::Run(
                Next | Previous
                    | MoveLeft
                    | MoveRight
                    | PreviousPane
                    | Cycle
                    | Left
                    | Right
                    | Up
                    | Down
                    | Wider
                    | Narrower
                    | Taller
                    | Shorter
            )
        )
    }
}

impl Tabs {
    pub(super) fn tab_shortcut(&self, k: &Keystroke, cx: &App) -> Option<usize> {
        let main = Modifiers::secondary_key(cx);
        if (k.modifiers == main | Modifiers::alt()
            || cfg!(target_os = "macos") && k.modifiers == main)
            && let [digit @ b'1'..=b'9'] = k.key.as_bytes()
        {
            let i = usize::from(*digit - b'1');
            return (i < self.groups.len()).then_some(i);
        }
        None
    }

    /// Run a shortcut of the window unless a terminal has the keyboard. That one
    /// first finishes a composition of its own, see `Client::key`.
    pub(super) fn tool_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &e.keystroke;
        if k.modifiers == Modifiers::default()
            || self.panel.is_some()
            || self.view_menu.is_some()
            || !w.is_window_active()
            || types_character(e, cx)
            || self.tool_composing(cx)
            || self
                .active_page()
                .is_some_and(|(_, page)| page.read(cx).focus.contains_focused(w, cx))
        {
            return false;
        }
        if let Some(i) = self.tab_shortcut(k, cx) {
            self.close_launcher(w, cx);
            self.select_view(self.groups[i].selected, w, cx);
            return true;
        }
        let Some(cmd) = self.keys.lookup(k) else {
            return false;
        };
        if cmd.is_editor() {
            return self
                .focused_views(w, cx)
                .is_some_and(|v| v.update(cx, |v, cx| v.fold_key(cmd, e.is_held, w, cx)));
        }
        let tool = self.focused_tool(w, cx);
        // Text size, scrollback and the clipboard belong to the focused terminal.
        if cmd.is_grid()
            || tool
                .as_ref()
                .is_some_and(|t| self.own_key(t, cmd, k, w, cx))
        {
            return false;
        }
        let closes = tool.is_some() && matches!(cmd, Cmd::ClosePane | Cmd::Detach);
        // A tab with only a plugin has no field that could need the key itself.
        if !closes
            && cmd != Cmd::DuplicateTab
            && self.command_unavailable(cmd, cx).is_some()
            && (tool.is_none() || shared(cmd, k))
        {
            return false;
        }
        if !e.is_held || Action::Run(cmd).repeats() {
            self.close_launcher(w, cx);
            // The field with the keyboard can be gone. Its tool cannot close then,
            // and the terminal behind it must not close instead.
            let lost = matches!(cmd, Cmd::ClosePane | Cmd::Detach)
                && self.focused_tool(w, cx).is_none()
                && self
                    .active_page()
                    .is_some_and(|(_, page)| !page.read(cx).focus.contains_focused(w, cx));
            if !lost {
                self.command(cmd, w, cx);
            }
        }
        true
    }

    /// Whether a tool uses this key itself, so that it wins over the window.
    fn own_key(&self, tool: &Item, cmd: Cmd, k: &Keystroke, w: &Window, cx: &App) -> bool {
        let (keys, typing) = match tool {
            Item::Sessions(_) => {
                // It opens new shells on the host shown in its picker.
                if self.sessions.view.is_some() && matches!(cmd, Cmd::Sessions | Cmd::NewTab) {
                    return true;
                }
                (SESSIONS, self.sessions.searching(w, cx))
            }
            Item::Builtin(kind, _) => {
                let keys = match kind {
                    Kind::Editor => EDITOR,
                    Kind::Files => FILES,
                    Kind::Git => "",
                };
                let pane = self.docks.panes.get(tool);
                (keys, pane.is_some_and(|p| p.view.read(cx).writing(w, cx)))
            }
            _ => return false,
        };
        k.modifiers.secondary(cx) && listed(k, keys) || typing && listed(k, "Ctrl+Shift+Z")
    }

    pub(super) fn launch_at(
        &mut self,
        reader: Option<&str>,
        split: Option<(Axis, bool)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((axis, _)) = split
            && !self.can_split(axis, w)
        {
            return self.present(
                super::Panel::ViewError(
                    "Enlarge this pane or close another view before splitting it again.".into(),
                ),
                w,
                cx,
            );
        }
        let placement = match (reader, split) {
            (None, None) => Placement::Tab,
            (None, Some((axis, before))) => Placement::Split(axis, before),
            (Some(id), None) => Placement::Chat(id.into()),
            (Some(id), Some((axis, before))) => Placement::ChatSplit(id.into(), axis, before),
        };
        self.connect(None, placement, w, cx);
    }

    /// The last used Editor of this window, if it shows text.
    fn text_editor(&self, cx: &App) -> Option<(Item, Entity<Views>)> {
        let item = self.views_of(Kind::Editor).into_iter().next()?;
        let view = self.editor(&item)?;
        view.read(cx).can_fold().then_some((item, view))
    }

    pub(super) fn command_unavailable(&self, cmd: Cmd, cx: &App) -> Option<&'static str> {
        if cmd.is_editor() && self.text_editor(cx).is_some() {
            return None;
        }
        self.unavailable(cmd, self.active_page().map(|(_, p)| p.read(cx)))
    }

    fn unavailable(&self, cmd: Cmd, page: Option<&Client>) -> Option<&'static str> {
        use Cmd::*;
        if let Some(reason) = crate::platform::unsupported(cmd) {
            return Some(reason);
        }
        match cmd {
            Sessions | Hosts | Plugins | Notifications | Search | FileSearch | HistorySearch
            | Files | FilesIcons | FilesList | FilesDetails | FilesHidden | FilesIgnored
            | Editor | Git | ChooseProject | ToggleBookmark | Palette | Keys | Help | Settings
            | NewWindow | Minimize | Maximize | Fullscreen | Tools | ScreenshotArea
            | ScreenshotAll | ScreenshotScroll | PickColor | CheckUpdates | PluginsOff
            | TabMenu | PaneMenu | Buttons => {
                return None;
            }
            // A terminal keeps these keys for its program.
            Fold | Unfold | FoldAll | UnfoldAll | FoldLevel1 | FoldLevel2 | FoldLevel3 => {
                return Some("Open a text file in the Editor first");
            }
            Permission => {
                let asked = page.is_some_and(|p| p.permission_request().is_some());
                return (!asked && !self.question_open())
                    .then_some("No agent is asking for permission.");
            }
            Claude | Codex | OpenCode
                if self.launchers.is_none() || page.is_some_and(|p| p.route.host().is_some()) =>
            {
                return Some("Requires a local launcher");
            }
            NewTab | Claude | Codex | OpenCode if page.is_none() => return None,
            ReopenTab => {
                return self.closed.is_empty().then_some("Nothing to reopen");
            }
            _ => {}
        }
        if self.groups.is_empty() {
            return Some("Open a tab first");
        }
        let disconnected = page.is_some_and(|p| matches!(p.mode, Mode::Disconnected));
        match cmd {
            DuplicateTab if !self.can_duplicate(self.group) => return Some(super::again::NO_COPY),
            CloseRight if self.group + 1 == self.groups.len() => {
                return Some("No tabs to the right");
            }
            CloseOthers | Next | Previous | MoveLeft | MoveRight if self.groups.len() < 2 => {
                return Some("Open another tab first");
            }
            Last if self.last_tab.is_none_or(|key| {
                !self
                    .groups
                    .iter()
                    .enumerate()
                    .any(|(i, g)| i != self.group && g.tree.contains(key))
            }) =>
            {
                return Some("Switch to another tab first");
            }
            Next | Previous | Last | Detach | ClosePane | CloseTab | CloseOthers | CloseRight
            | TabColor => {
                return None;
            }
            Reconnect => return (!disconnected).then_some("Available after disconnection"),
            _ if disconnected => return Some("Reconnect this tab first"),
            AcpChat if !page.is_some_and(Client::offers_acp) => {
                return Some("Start an agent with ACP in this terminal first");
            }
            PreviousUserMessage | NextUserMessage if !page.is_some_and(Client::in_chat) => {
                return Some("Open Chat first");
            }
            ConnectionLog if !page.is_some_and(Client::is_acp_chat) => {
                return Some("Open a Chat over ACP first");
            }
            Promote if matches!(self.groups[self.group].tree, Tile::Pane(_)) => {
                return Some("Split a pane first");
            }
            Zoom | Balance | Rotate | Wider | Narrower | Shorter | Taller | Left | Right | Up
            | Down
                if !self.can_zoom() =>
            {
                return Some("Split a pane first");
            }
            _ => {}
        }
        let Some(page) = page else {
            return (cmd.is_grid() || matches!(cmd, Find | HostFiles))
                .then_some("Return to Terminal first");
        };
        match cmd {
            HostFiles if page.route.host().is_none() => {
                Some("Open a terminal on an SSH host first")
            }
            ClearScrollback if page.view.watching() => {
                Some("Watching only. Take control to type or scroll.")
            }
            ClearScrollback | LineUp | LineDown | PageUp | PageDown | Start | End
                if page.frame.mode("alt") =>
            {
                Some("Application controls scrolling")
            }
            Find if page.in_chat() => None,
            Copy | Paste | Primary if page.original_active() => None,
            _ if (cmd.is_grid() || cmd == Find) && !matches!(page.mode, Mode::Terminal) => {
                Some("Return to Terminal first")
            }
            _ => None,
        }
    }

    pub(super) fn command(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        // The tool with the keyboard closes, never the terminal behind it.
        if matches!(cmd, Cmd::ClosePane | Cmd::Detach)
            && let Some(tool) = self.focused_tool(w, cx)
        {
            return self.close_item(&tool, w, cx);
        }
        if let Err(reason) = self.run_command(cmd, w, cx) {
            if let Some((_, page)) = self.active_page() {
                page.update(cx, |p, cx| p.refuse(reason, cx));
            } else {
                self.present(super::Panel::ViewError(reason.into()), w, cx);
            }
        }
    }

    pub(super) fn run_command(
        &mut self,
        cmd: Cmd,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        use Cmd::*;
        if let Some(reason) = self.command_unavailable(cmd, cx) {
            return Err(reason);
        }
        let i = self.group;
        let n = self.groups.len();
        match cmd {
            NewTab => self.connect(None, Placement::Tab, w, cx),
            FileSearch if let Some(view) = self.focused_host(w, cx) => {
                view.update(cx, |view, cx| view.open_search(w, cx));
            }
            Search | FileSearch | HistorySearch | Palette | Help => {
                self.open_search(Request::Section(cmd), w, cx)
            }
            Rename => self.open_titles(i, w, cx),
            TabColor => self.color_menu(w, cx),
            DuplicateTab => self.show_duplicate(i, w, cx),
            ReopenTab => {
                if let Err(e) = self.reopen_closed(None, w, cx) {
                    self.present(super::Panel::ViewError(e.to_string()), w, cx);
                }
            }
            Next => self.select_view(self.groups[(i + 1) % n].selected, w, cx),
            Previous => self.select_view(self.groups[(i + n - 1) % n].selected, w, cx),
            Last => self.select_view(self.last_tab.unwrap(), w, cx),
            MoveLeft | MoveRight => {
                let to = if cmd == MoveLeft {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(n - 1)
                };
                self.move_tab(i, to, w, cx);
            }
            Detach => self.request_close(Close::Detach(self.groups[i].selected), w, cx),
            ClosePane => self.request_close(Close::Pane(self.groups[i].selected), w, cx),
            CloseTab => self.request_close(Close::Tab(i), w, cx),
            CloseOthers => self.request_close(Close::Others(i), w, cx),
            CloseRight => self.request_close(Close::Right(i), w, cx),
            SplitRight | SplitLeft | SplitDown | SplitUp => {
                let axis = if matches!(cmd, SplitRight | SplitLeft) {
                    Axis::Across
                } else {
                    Axis::Down
                };
                self.launch_at(
                    None,
                    Some((axis, matches!(cmd, SplitLeft | SplitUp))),
                    w,
                    cx,
                );
            }
            Cycle | PreviousPane => self.cycle(cmd == PreviousPane, w, cx),
            Zoom => self.toggle_zoom(w, cx),
            Left | Right | Up | Down => {
                let target = self.neighbour(cmd).ok_or("No pane in that direction.")?;
                self.select_view(target, w, cx);
            }
            Promote => {
                let old = &mut self.groups[i];
                let id = old.selected;
                let sibling = old.tree.members(id).iter().copied().find(|&key| key != id);
                assert!(old.tree.remove(id));
                old.selected = sibling.unwrap_or_else(|| old.tree.first());
                self.groups.insert(i + 1, Group::new(id));
                self.zoomed = None;
                self.select_view(id, w, cx);
            }
            Balance | Rotate | Wider | Narrower | Taller | Shorter => {
                let g = &mut self.groups[i];
                let ok = match cmd {
                    Balance => {
                        g.tree.balance();
                        true
                    }
                    Rotate => {
                        g.tree.rotate();
                        true
                    }
                    _ => {
                        let axis = if matches!(cmd, Wider | Narrower) {
                            Axis::Across
                        } else {
                            Axis::Down
                        };
                        g.tree.adjust(
                            g.selected,
                            axis,
                            if matches!(cmd, Wider | Taller) {
                                0.05
                            } else {
                                -0.05
                            },
                        )
                    }
                };
                if !ok {
                    return Err("No matching divider in this tab.");
                }
                self.zoomed = None;
                self.refresh_layout(w, cx);
            }
            Notifications => self.open_popup(Which::Notifications, true, w, cx),
            Sessions => self.browse(w, cx),

            Claude | Codex | OpenCode => {
                self.connect(None, Placement::chat(cmd).unwrap(), w, cx);
            }
            AcpChat => self.perform_action(super::Action::ForegroundAcp, w, cx),
            ConnectionLog => {
                self.perform_action(super::Action::ConnectionLog(self.terminal().0), w, cx)
            }
            PreviousUserMessage | NextUserMessage => {
                self.terminal().1.update(cx, |page, cx| {
                    page.jump_user_message(cmd == PreviousUserMessage, w, cx);
                });
            }
            Reconnect => self.reconnect(w, cx),
            FilesIcons | FilesList | FilesDetails | FilesHidden | FilesIgnored => {
                self.open_tool(self.builtin(Kind::Files), w, cx);
                let files = self.ensure_views(Kind::Files, w, cx);
                files.update(cx, |v, cx| match cmd {
                    FilesIcons => v.set_mode(LookMode::Icons, cx),
                    FilesList => v.set_mode(LookMode::List, cx),
                    FilesDetails => v.set_mode(LookMode::Details, cx),
                    FilesHidden => v.toggle_hidden(cx),
                    _ => v.toggle_ignored(cx),
                });
            }
            Files | Editor | Git => {
                let kind = match cmd {
                    Files => Kind::Files,
                    Editor => Kind::Editor,
                    _ => Kind::Git,
                };
                self.open_tool(self.builtin(kind), w, cx);
            }
            ChooseProject => self.show_projects(w, cx),
            ToggleBookmark => return self.toggle_bookmark(w, cx),
            HostFiles => self.files_on_host(w, cx),
            Find => self.find(w, cx),
            Fold | Unfold | FoldAll | UnfoldAll | FoldLevel1 | FoldLevel2 | FoldLevel3 => {
                if let Some((item, view)) = self.text_editor(cx) {
                    self.open_tool(item, w, cx);
                    view.update(cx, |v, cx| v.run_fold(cmd, w, cx));
                }
            }

            NewWindow => self.new_program_window(None, w, cx),
            Minimize => w.minimize_window(),
            Maximize => crate::platform::window::zoom(w),
            Fullscreen => w.toggle_fullscreen(),
            Settings | Keys | Hosts | Plugins => self.open_settings(cmd, w, cx),
            Tools => self.open_popup(Which::Tools, true, w, cx),
            TabMenu | PaneMenu => self.open_launcher(cmd == PaneMenu, w, cx),
            Permission => self.focus_question(w, cx),
            Buttons => self.walk_bars(w, cx),
            ScreenshotArea => self.screenshot_area(cx),
            ScreenshotAll => return self.capture_current(w, cx),
            ScreenshotScroll if self.scroll_shot_active() => self.stop_scroll_shot(cx),
            ScreenshotScroll => self.start_scroll_shot(w, cx),
            PickColor => self.pick_color(cx),
            CheckUpdates => self.check_updates(cx),
            PluginsOff => self.perform_action(super::Action::PluginOff(None), w, cx),
            Copy | Paste | Primary | ClearScrollback | LineUp | LineDown | PageUp | PageDown
            | Start | End | FontUp | FontDown | FontReset => {
                self.terminal()
                    .1
                    .update(cx, |p, cx| p.terminal_command(cmd, w, cx));
            }
        }
        Ok(())
    }
}

impl Tile {
    pub(super) fn balance(&mut self) {
        if let Self::Split {
            fraction, panes, ..
        } = self
        {
            *fraction = 0.5;
            for child in panes.iter_mut() {
                child.balance()
            }
        }
    }
    fn adjust(&mut self, id: u64, want: Axis, delta: f32) -> bool {
        let Self::Split {
            fraction,
            axis,
            panes,
        } = self
        else {
            return false;
        };
        let second = panes[1].contains(id);
        if panes[usize::from(second)].adjust(id, want, delta) {
            return true;
        }
        if *axis != want {
            return false;
        }
        *fraction = (*fraction + if second { -delta } else { delta }).clamp(LEAST, 1. - LEAST);
        true
    }
    pub(super) fn rotate(&mut self) {
        fn shift(tile: &mut Tile, previous: &mut Tile) {
            match tile {
                Tile::Pane(_) | Tile::Stack { .. } => std::mem::swap(previous, tile),
                Tile::Split { panes, .. } => {
                    for p in panes.iter_mut() {
                        shift(p, previous)
                    }
                }
            }
        }
        let mut last = &*self;
        while let Tile::Split { panes, .. } = last {
            last = &panes[1]
        }
        let mut previous = last.clone();
        shift(self, &mut previous)
    }
}

#[test]
fn rotate_moves_each_stack_with_its_active_tab_and_preserves_the_split() {
    let mut tree = Tile::Pane(1);
    tree.stack(1, 2);
    tree.split(2, 3, Axis::Across, false);
    tree.split(3, 4, Axis::Down, false);
    tree.stack(4, 5);
    tree.activate(4);
    tree.rotate();

    let Tile::Split { panes, .. } = &tree else {
        panic!("lost horizontal split");
    };
    assert_eq!(panes[0].members(4), &[4, 5]);
    assert_eq!(panes[0].first(), 4);
    let Tile::Split { panes, .. } = &panes[1] else {
        panic!("lost vertical split");
    };
    assert_eq!(panes[0].members(2), &[1, 2]);
    assert_eq!(panes[0].first(), 2);
    assert_eq!(panes[1].first(), 3);
}
