//! Window-level command resolution. All UI actions converge on Tabs::action.
//! Parameterized operations (such as selecting a particular PTY) stay internal.
use super::{
    Action, Axis, Client, Close, Group, Harness, Mode, Side, Tabs, docks::Item, layout::Tile,
};
use crate::views::Kind;
use gladterm_control::Action as Cmd;
use gpui::{App, Context, KeyDownEvent, Window};

impl Client {
    pub fn shortcut(&self, ev: &KeyDownEvent, cx: &App) -> Option<Action> {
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
        (tabs.unavailable(cmd, self).is_none()).then_some(Action::Run(cmd))
    }
}

impl Tabs {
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
            Palette | Keys | Help | Settings | Detach | Hosts | CloseTab | CloseOthers
            | CloseRight | Minimize | Maximize | Fullscreen => None,
            Reconnect if !matches!(page.mode, Mode::Disconnected) => {
                Some("Available after disconnection")
            }
            Reconnect => None,
            _ if matches!(page.mode, Mode::Disconnected) => Some("Reconnect this tab first"),
            Claude | Codex if self.launchers.is_none() || page.route.host().is_some() => {
                Some("Requires a local launcher")
            }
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
            Zoom | Balance | Rotate | Promote | Wider | Narrower | Shorter | Taller | Left
            | Right | Up | Down
                if !split =>
            {
                Some("Split a pane first")
            }
            LineUp | LineDown | PageUp | PageDown | Start | End if page.frame.mode("alt") => {
                Some("Application controls scrolling")
            }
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
        let page = self.pages[self.current].1.clone();
        if let Some(reason) = self.unavailable(cmd, page.read(cx)) {
            return Err(reason);
        }
        let i = self.group;
        let n = self.groups.len();
        let a = match cmd {
            NewTab => Action::Open,
            Search => Action::SearchTabs,
            Rename => Action::RenameTab(i),
            Next => self.group_action((i + 1) % n),
            Previous => self.group_action((i + n - 1) % n),
            Last => Action::Select(self.last_tab.unwrap()),
            MoveLeft | MoveRight => {
                let to = if cmd == MoveLeft {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(n - 1)
                };
                self.move_tab(i, to, cx);
                return Ok(());
            }
            Detach => Action::Detach,
            CloseTab => Action::Close(Close::Tab(i)),
            CloseOthers => Action::Close(Close::Others(i)),
            CloseRight => Action::Close(Close::Right(i)),
            SplitRight | SplitLeft | SplitDown | SplitUp => {
                let axis = if matches!(cmd, SplitRight | SplitLeft) {
                    Axis::Across
                } else {
                    Axis::Down
                };
                self.start_split(axis, matches!(cmd, SplitLeft | SplitUp), w, cx);
                return Ok(());
            }
            Cycle | PreviousPane => {
                self.cycle(cmd == PreviousPane, w, cx);
                return Ok(());
            }
            Zoom => Action::ZoomPane,
            Left | Right | Up | Down => {
                Action::Select(self.neighbour(cmd).ok_or("No pane in that direction.")?)
            }
            Promote => {
                let id = self.pages[self.current].0;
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
                return Ok(());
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
                return Ok(());
            }
            Board => Action::Board,
            Sessions => Action::Sessions,
            Hosts => Action::Hosts,
            Claude => Action::Chat(Harness::Claude),
            Codex => Action::Chat(Harness::Codex),
            Reconnect => Action::Reconnect,
            Layout => Action::Layout,
            DockLeft => Action::Toggle(Side::Left),
            DockRight => Action::Toggle(Side::Right),
            DockBottom => Action::Toggle(Side::Bottom),
            Yazi => {
                self.open_yazi(w, cx);
                return Ok(());
            }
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
                return Ok(());
            }
            Find | QuickSelect => {
                self.find(cmd == QuickSelect, w, cx);
                return Ok(());
            }
            Settings => Action::Preferences,
            Plugins => Action::Plugins,
            Minimize | Maximize | Fullscreen => {
                match cmd {
                    Minimize => w.minimize_window(),
                    Maximize => w.zoom_window(),
                    _ => w.toggle_fullscreen(),
                }
                return Ok(());
            }
            Palette | Keys | Help => {
                self.open_palette(cmd, w, cx);
                return Ok(());
            }
            Copy | Paste | Primary | LineUp | LineDown | PageUp | PageDown | Start | End
            | FontUp | FontDown | FontReset => {
                page.update(cx, |p, cx| p.terminal_command(cmd, w, cx));
                return Ok(());
            }
        };
        self.action(&page, &a, w, cx);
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
