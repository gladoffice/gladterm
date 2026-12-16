//! Window commands shared by shortcuts, menus, the palette and local control.
use super::{
    Action, Axis, Client, Close, Group, Mode, Placement, Side, Tabs, docks::Item, layout::Tile,
};
use crate::views::Kind;
use gladterm_control::Action as Cmd;
use gpui::{App, Context, KeyDownEvent, Window};

impl Client {
    pub fn shortcut(&self, ev: &KeyDownEvent, w: &Window, cx: &App) -> Option<Action> {
        let k = &ev.keystroke;
        let m = k.modifiers;
        if !m.secondary(cx) && !m.shift && !m.alt {
            return None;
        }
        let owner = self.tabs.upgrade()?;
        let tabs = owner.read(cx);
        if m == gpui::Modifiers::secondary_key(cx) | gpui::Modifiers::alt()
            && let [digit @ b'1'..=b'9'] = k.key.as_bytes()
        {
            let i = usize::from(*digit - b'1');
            return (i < tabs.groups.len()).then(|| tabs.group_action(i));
        }
        let cmd = tabs.keys.lookup(k)?;
        // The composer owns Redo even in a split.
        if k.key == "z"
            && m == gpui::Modifiers::secondary_key(cx) | gpui::Modifiers::shift()
            && self.reader.editor.read(cx).focus.is_focused(w)
        {
            return None;
        }
        // A disabled launcher shortcut must never reach the shell as Ctrl+D.
        (matches!(cmd, Cmd::Claude | Cmd::Codex | Cmd::OpenCode)
            || tabs.unavailable(cmd, self).is_none())
        .then_some(Action::Run(cmd))
    }
}

impl Tabs {
    pub(super) fn launch_at(
        &mut self,
        cmd: Cmd,
        split: Option<(Axis, bool)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((axis, before)) = split else {
            return self.command(cmd, w, cx);
        };
        // A dock can have focus while the selected pane is on another host.
        let target = self.tab_page(&self.groups[self.group], cx);
        if let Some(reason) = self.unavailable(cmd, target) {
            return self.present(super::Panel::ViewError(reason.into()), w, cx);
        }
        if !self.can_split(axis, w) {
            return self.present(
                super::Panel::ViewError(
                    "Enlarge this pane or hide a dock before splitting it again.".into(),
                ),
                w,
                cx,
            );
        }
        let placement = match Placement::chat(cmd) {
            Some(Placement::Chat(plugin)) => Placement::ChatSplit(plugin, axis, before),
            _ => Placement::Split(axis, before),
        };
        self.connect(None, placement, w, cx);
    }

    pub(super) fn unavailable(&self, cmd: Cmd, page: &Client) -> Option<&'static str> {
        use Cmd::*;
        let split = self.can_zoom();
        match cmd {
            CloseTab | CloseOthers | CloseRight
                if self.docks.yazi == Some(self.pages[self.current].0) =>
            {
                Some("Select a tab outside the dock first")
            }
            CloseOthers if self.groups.len() < 2 => Some("Open another tab first"),
            CloseRight if self.group + 1 == self.groups.len() => Some("No tabs to the right"),
            Next | Previous | MoveLeft | MoveRight if self.groups.len() < 2 => {
                Some("Open another tab first")
            }
            Last if self.last_tab.is_none_or(|key| {
                !self
                    .groups
                    .iter()
                    .enumerate()
                    .any(|(i, g)| i != self.group && g.tree.contains(key))
            }) =>
            {
                Some("Switch to another tab first")
            }
            Search | Next | Previous | Last => None,
            Palette | Keys | Help | Settings | Detach | Sessions | Hosts | CloseTab
            | CloseOthers | CloseRight | Minimize | Maximize | Fullscreen => None,
            Reconnect if !matches!(page.mode, Mode::Disconnected) => {
                Some("Available after disconnection")
            }
            Reconnect => None,
            _ if matches!(page.mode, Mode::Disconnected) => Some("Reconnect this tab first"),
            Claude | Codex | OpenCode
                if self.launchers.is_none() || page.route.host().is_some() =>
            {
                Some("Requires a local launcher")
            }
            Zoom | Balance | Rotate | Promote | Wider | Narrower | Shorter | Taller | Left
            | Right | Up | Down
                if !split =>
            {
                Some("Split a pane first")
            }
            ClearScrollback if page.view.watching() => {
                Some("Watching only. Take control to type or scroll.")
            }
            ClearScrollback | LineUp | LineDown | PageUp | PageDown | Start | End
                if page.frame.mode("alt") =>
            {
                Some("Application controls scrolling")
            }
            Find | QuickSelect if page.in_chat() => None,
            _ if (cmd.is_grid() || matches!(cmd, Find | QuickSelect))
                && !matches!(page.mode, Mode::Terminal) =>
            {
                Some("Return to Terminal first")
            }
            _ => None,
        }
    }

    pub(super) fn command(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        if let Err(reason) = self.run_command(cmd, w, cx) {
            self.pages[self.current]
                .1
                .update(cx, |p, cx| p.status(reason, cx));
        }
    }

    pub(super) fn run_command(
        &mut self,
        cmd: Cmd,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        use Cmd::*;
        let (id, page) = self.pages[self.current].clone();
        if let Some(reason) = self.unavailable(cmd, page.read(cx)) {
            return Err(reason);
        }
        let i = self.group;
        let n = self.groups.len();
        match cmd {
            NewTab => self.open(None, w, cx),
            Search => self.open_titles(None, w, cx),
            Rename => self.open_titles(Some(i), w, cx),
            Next => self.select_pane(self.groups[(i + 1) % n].selected, w, cx),
            Previous => self.select_pane(self.groups[(i + n - 1) % n].selected, w, cx),
            Last => self.select_pane(self.last_tab.unwrap(), w, cx),
            MoveLeft | MoveRight => {
                let to = if cmd == MoveLeft {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(n - 1)
                };
                self.move_tab(i, to, w, cx);
            }
            Detach => self.request_close(Close::Pane(id), w, cx),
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
                    NewTab,
                    Some((axis, matches!(cmd, SplitLeft | SplitUp))),
                    w,
                    cx,
                );
            }
            Cycle | PreviousPane => self.cycle(cmd == PreviousPane, w, cx),
            Zoom => self.toggle_zoom(w, cx),
            Left | Right | Up | Down => {
                let target = self.neighbour(cmd).ok_or("No pane in that direction.")?;
                self.select_pane(target, w, cx);
            }
            Promote => {
                let old = self.groups.remove(i);
                let mut keep = self
                    .pages
                    .iter()
                    .map(|p| p.0)
                    .filter(|k| *k != id)
                    .collect();
                self.groups.insert(i, old.retain(&mut keep).unwrap());
                self.groups.insert(i + 1, Group::new(id));
                self.zoomed = None;
                self.select(self.current, w, cx);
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
                self.reflow(w, cx);
            }
            Board => self.toggle_board(w, cx),
            Sessions => self.browse(w, cx),
            Hosts => self.open_hosts(w, cx),
            Claude | Codex | OpenCode => {
                self.connect(None, Placement::chat(cmd).unwrap(), w, cx);
            }
            Reconnect => self.reconnect(w, cx),
            Layout => self.layout_menu(w, cx),
            DockLeft => self.toggle(Side::Left, w, cx),
            DockRight => self.toggle(Side::Right, w, cx),
            DockBottom => self.toggle(Side::Bottom, w, cx),
            Yazi => self.open_yazi(w, cx),
            Files | Text | Hex | History | Diff => {
                let kind = match cmd {
                    Files => Kind::Files,
                    Text => Kind::Text,
                    Hex => Kind::Hex,
                    History => Kind::History,
                    _ => Kind::Diff,
                };
                self.docks.display(Item::Builtin(kind));
                self.docks_changed(w, cx);
            }
            Find | QuickSelect => self.find(cmd == QuickSelect, w, cx),
            Settings => self.preferences(w, cx),
            Plugins => self.pick_plugins(w, cx),
            Minimize => w.minimize_window(),
            Maximize => w.zoom_window(),
            Fullscreen => w.toggle_fullscreen(),
            Palette | Keys | Help => self.open_palette(cmd, w, cx),
            Copy | Paste | Primary | ClearScrollback | LineUp | LineDown | PageUp | PageDown
            | Start | End | FontUp | FontDown | FontReset => {
                page.update(cx, |p, cx| p.terminal_command(cmd, w, cx));
            }
        }
        Ok(())
    }
}

impl Tile {
    fn balance(&mut self) {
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
        *fraction = (*fraction + if second { -delta } else { delta }).clamp(0.05, 0.95);
        true
    }
    fn rotate(&mut self) {
        fn shift(tile: &mut Tile, previous: &mut u64) {
            match tile {
                Tile::Pane(id) => std::mem::swap(previous, id),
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
        let mut previous = last.first();
        shift(self, &mut previous)
    }
}
