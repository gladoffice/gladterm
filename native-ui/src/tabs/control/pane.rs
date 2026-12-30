//! `gladterm pane`. The commands that change something run one after the other,
//! in the order in which they arrived.
mod close;
mod open;
mod queue;
mod size;

pub(super) use open::New;
pub(in crate::tabs) use queue::Queue;
pub(super) use size::NEW;

use super::{Answer, Order};
use crate::tabs::{
    Tabs,
    docks::Item,
    layout::{Axis, NEW_TOOL, Tile},
    pane_drag::Source,
    windows::Open,
};
use anyhow::{Result, anyhow, ensure};
use gladterm_control::{
    Direction,
    commands::{
        Failure,
        pane::{Destination, Font, InWindow, Pane, PaneList, Place, Placed, Size, Toward},
    },
};
use gpui::{App, AsyncWindowContext, Context, FocusHandle, WeakEntity, Window};
use queue::when_free;

fn closed() -> anyhow::Error {
    Failure::missing("The pane was closed meanwhile. See pane list.").into()
}

/// What the user looks at and types into before a change.
struct Before {
    selected: Option<u64>,
    zoomed: Option<u64>,
    focus: Option<FocusHandle>,
    /// The keyboard belongs to the selected pane and not to a dock.
    inside: bool,
}

impl Before {
    /// Give the keyboard back to a dock that had it.
    fn return_keyboard(&self, w: &mut Window, cx: &mut App) {
        if let Some(focus) = self.focus.as_ref().filter(|_| !self.inside) {
            w.focus(focus, cx);
        }
    }
}

impl Tabs {
    /// Let `--to-tab` mean a pane. The tab can get another position.
    pub(super) fn pin_destination(
        &self,
        request: &mut InWindow,
        window: u64,
        cx: &App,
    ) -> Result<(), Failure> {
        if let InWindow::Move {
            beside,
            to_tab,
            to_window,
            ..
        } = request
            && beside.is_none()
            && let Some(tab) = to_tab.take()
        {
            let dest = match to_window {
                Some(id) if *id != window => self
                    .other_windows(cx)
                    .find(|tabs| tabs.window_number() == Some(*id))
                    .ok_or_else(|| missing_window(*id))?,
                _ => self,
            };
            *beside = Some(dest.selected_in(tab)?);
        }
        Ok(())
    }

    /// The selected pane of a tab, from 1.
    fn selected_in(&self, tab: usize) -> Result<u64, Failure> {
        tab.checked_sub(1)
            .and_then(|index| self.groups.get(index))
            .map(|group| group.selected)
            .ok_or_else(|| Failure::missing(format!("No tab {tab}. See tab list.")))
    }

    pub(super) fn pane_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        if matches!(request, InWindow::List {}) {
            return Answer::now(self.pane_list(order.window, cx));
        }
        let pane = order.pane()?;
        // Take the turn now. The task starts later.
        let turn = self.layout_queue.enter();
        let focus = order.focus;
        let window = order.window;
        macro_rules! change {
            ($work:expr) => {
                Answer::later(
                    cx.spawn_in(w, async move |this, cx| {
                        turn.wait().await;
                        when_free(&this, cx, $work).await
                    }),
                    cx,
                )
            };
        }
        match request {
            InWindow::List {} => unreachable!(),
            InWindow::Split {
                side,
                size,
                whole_tab,
                directory,
                env,
                agent,
                tool,
                argv,
            } => {
                let new = open::New {
                    beside: pane,
                    side,
                    size,
                    whole: whole_tab,
                    focus,
                };
                let program = open::Program {
                    directory: directory.map(|path| path.0),
                    env,
                    agent,
                    argv,
                };
                self.split_command(new, program, tool, turn, order, w, cx)
            }
            InWindow::Attach {
                show,
                side,
                size,
                watch,
            } => {
                let new = open::New {
                    beside: pane,
                    side: side.unwrap_or(Direction::Right),
                    size,
                    whole: false,
                    focus,
                };
                self.attach_command(new, show, watch, turn, order, w, cx)
            }
            InWindow::Close {
                keep,
                end,
                force,
                save,
                discard,
            } => {
                let how = close::How {
                    keep,
                    end,
                    force,
                    save,
                    discard,
                };
                self.close_command(pane, how, turn, order, w, cx)
            }
            InWindow::Focus { toward } => change!(move |tabs, w, cx| {
                let key = match toward {
                    Some(toward) => tabs.toward(pane, toward)?,
                    None => pane,
                };
                tabs.tab_with(key).ok_or_else(closed)?;
                tabs.select_view(key, w, cx);
                tabs.placed(key, window, cx)
            }),
            InWindow::Move {
                beside,
                stack,
                to_tab,
                new_tab,
                to_window,
                new_window,
                side,
                size,
            } => {
                let place = Destination {
                    beside,
                    stack,
                    to_tab,
                    new_tab,
                    to_window,
                    new_window,
                    side,
                    size,
                }
                .place()?;
                let to_window = to_window.filter(|id| *id != window);
                if to_window.is_none() && place != Place::NewWindow {
                    return change!(move |tabs, w, cx| {
                        tabs.tab_with(pane).ok_or_else(closed)?;
                        let before = tabs.before(w, cx);
                        tabs.put_pane(pane, place, focus, w, cx)?;
                        tabs.restore(before, pane, focus, w, cx);
                        tabs.placed(pane, window, cx)
                    });
                }
                Answer::later(
                    cx.spawn_in(w, async move |this, cx| {
                        turn.wait().await;
                        match to_window {
                            Some(id) => move_to_window(this, pane, id, place, focus, cx).await,
                            None => move_to_new_window(this, pane, focus, cx).await,
                        }
                    }),
                    cx,
                )
            }
            InWindow::Swap { toward, with } => {
                if toward.is_some() == with.is_some() {
                    return Err(Failure::usage("Choose a direction or --with PANE.").into());
                }
                change!(move |tabs, w, cx| {
                    let other = match toward {
                        Some(toward) => tabs.toward(pane, toward)?,
                        None => with.unwrap(),
                    };
                    let before = tabs.before(w, cx);
                    tabs.swap_panes(pane, other, focus)?;
                    tabs.restore(before, pane, focus, w, cx);
                    tabs.placed(pane, window, cx)
                })
            }
            InWindow::Rotate {} => change!(move |tabs, w, cx| {
                tabs.divided(pane)?.rotate();
                tabs.refresh_layout(w, cx);
                Ok(())
            }),
            InWindow::Resize { cols, rows } => {
                if cols.is_none() && rows.is_none() {
                    return Err(Failure::usage("Use --cols SIZE, --rows SIZE or both.").into());
                }
                change!(move |tabs, w, cx| {
                    let index = tabs.tab_with(pane).ok_or_else(closed)?;
                    let mut tree = tabs.groups[index].tree.clone();
                    for (axis, size) in [(Axis::Across, cols), (Axis::Down, rows)] {
                        if let Some(size) = size {
                            let whole = tabs.geometry.center.length(axis);
                            let metrics = tabs.metrics(pane, cx);
                            tabs.fit(&mut tree, pane, (axis, size), Some(whole), metrics, cx)?;
                        }
                    }
                    tabs.groups[index].tree = tree;
                    tabs.refresh_layout(w, cx);
                    tabs.placed(pane, window, cx)
                })
            }
            InWindow::Balance { nearest } => change!(move |tabs, w, cx| {
                if nearest {
                    let index = tabs.tab_with(pane).ok_or_else(closed)?;
                    let tree = &tabs.groups[index].tree;
                    let (shown, ..) = tabs.shown(tree, pane).ok_or_else(closed)?;
                    let bar = size::divider(tabs.divide(tree), shown, None).ok_or_else(alone)?;
                    tabs.groups[index].tree.drag(bar.second, 0.5);
                } else {
                    tabs.divided(pane)?.balance();
                }
                tabs.refresh_layout(w, cx);
                Ok(())
            }),
            InWindow::Zoom { off } => change!(move |tabs, w, cx| {
                let index = tabs.tab_with(pane).ok_or_else(closed)?;
                if off {
                    if index == tabs.group && tabs.zoomed.is_some() {
                        tabs.toggle_zoom(w, cx);
                    }
                    return Ok(());
                }
                tabs.divided(pane)?;
                if index != tabs.group || tabs.groups[index].selected != pane {
                    if !focus {
                        return Err(Failure::usage(
                            "Only the selected pane of the visible tab can fill it. Add --focus to select this pane.",
                        )
                        .into());
                    }
                    tabs.select_view(pane, w, cx);
                }
                if tabs.zoomed.is_none() {
                    tabs.toggle_zoom(w, cx);
                }
                Ok(())
            }),
            InWindow::Rename { title, reset } => {
                let title = match (title, reset) {
                    (Some(title), false) if !title.trim().is_empty() => title,
                    (None, true) => String::new(),
                    _ => return Err(Failure::usage("Use a title or --reset.").into()),
                };
                Answer::later(
                    cx.spawn_in(w, async move |this, cx| {
                        turn.wait().await;
                        let reply = this.update(cx, |tabs, cx| {
                            let client = tabs.terminal_in(pane).ok_or_else(|| {
                                anyhow!("Only a terminal has a name. For a tab use tab rename.")
                            })?;
                            let page = client.read(cx);
                            ensure!(
                                !page.view.watching(),
                                "This pane only watches the session. Take control first."
                            );
                            page.view.rename(&title).map_err(anyhow::Error::msg)
                        })??;
                        reply
                            .recv()
                            .await
                            .map_err(|_| anyhow!("Connection lost. See terminal list."))?
                            .map_err(anyhow::Error::msg)?;
                        Ok(())
                    }),
                    cx,
                )
            }
            InWindow::Font { size, reset } => {
                let change = size.as_deref().map(font_size).transpose()?;
                if reset && change.is_some() {
                    return Err(Failure::usage("Use --size or --reset.").into());
                }
                // It touches no other pane, so an open dialog does not matter.
                Answer::later(
                    cx.spawn_in(w, async move |this, cx| {
                        turn.wait().await;
                        this.update_in(cx, |tabs, w, cx| {
                            let client = tabs.terminal_in(pane).cloned().ok_or_else(|| {
                                anyhow!("Only a terminal pane has its own text size.")
                            })?;
                            client.update(cx, |page, cx| {
                                let now = page.grid.metrics.font;
                                let next = change.map(|change| change.apply(now)).transpose()?;
                                if reset || next.is_some() {
                                    page.set_font(next, w, cx);
                                }
                                Ok(Font {
                                    pane,
                                    size: page.grid.metrics.font,
                                })
                            })
                        })?
                    }),
                    cx,
                )
            }
        }
    }

    fn pane_list(&self, window: u64, cx: &App) -> PaneList {
        let mut panes = Vec::new();
        for (index, group) in self.groups.iter().enumerate() {
            let title = self.tab_title(index, cx);
            group.tree.for_each_pane(&mut |key| {
                let shown = index == self.group
                    && group.tree.visible(key)
                    && self.zoomed.is_none_or(|zoomed| zoomed == key);
                let page = self.terminal_in(key).map(|client| client.read(cx));
                let (cols, rows) = page.map_or_else(
                    || self.cells(&group.tree, key, cx).unwrap_or_default(),
                    |page| (page.frame.cols, page.frame.rows),
                );
                panes.push(Pane {
                    pane: key,
                    tab: index + 1,
                    kind: self.tools.get(&key).map_or("terminal", Item::kind).into(),
                    session: page.map(|page| page.view.id),
                    instance: page.map(|page| page.view.instance.clone()),
                    host: page.and_then(|page| Some(page.route.host()?.target.to_string())),
                    title: title.clone(),
                    active: index == self.group && group.selected == key,
                    visible: shown,
                    zoomed: self.zoomed == Some(key),
                    stack: group
                        .tree
                        .members(key)
                        .iter()
                        .copied()
                        .filter(|other| *other != key)
                        .collect(),
                    watching: page.is_some_and(|page| page.view.watching()),
                    rows,
                    cols,
                });
            });
        }
        PaneList { window, panes }
    }

    fn placed(&self, key: u64, window: u64, cx: &App) -> Result<Placed> {
        let index = self.tab_with(key).ok_or_else(closed)?;
        let (cols, rows) = self
            .cells(&self.groups[index].tree, key, cx)
            .unwrap_or_default();
        Ok(Placed {
            window,
            tab: index + 1,
            pane: key,
            session: self.terminal_in(key).map(|c| c.read(cx).view.id),
            rows,
            cols,
        })
    }

    /// The division of the tab with this pane.
    fn divided(&mut self, pane: u64) -> Result<&mut Tile> {
        let index = self.tab_with(pane).ok_or_else(closed)?;
        let tree = &mut self.groups[index].tree;
        ensure!(matches!(tree, Tile::Split { .. }), alone());
        Ok(tree)
    }

    fn toward(&self, pane: u64, toward: Toward) -> Result<u64> {
        let index = self.tab_with(pane).ok_or_else(closed)?;
        let tree = &self.groups[index].tree;
        let (panes, _) = self.divide(tree);
        let members = tree.members(pane);
        let here = panes
            .iter()
            .position(|(key, _)| members.contains(key))
            .ok_or_else(closed)?;
        let direction = match toward {
            Toward::Next | Toward::Previous => {
                let step = if toward == Toward::Next {
                    1
                } else {
                    panes.len() - 1
                };
                return Ok(panes[(here + step) % panes.len()].0);
            }
            Toward::Left => Direction::Left,
            Toward::Right => Direction::Right,
            Toward::Up => Direction::Up,
            Toward::Down => Direction::Down,
        };
        Self::nearest(tree, &panes, panes[here].0, direction.focus_action())
            .ok_or_else(|| Failure::missing("No pane in that direction.").into())
    }

    fn before(&self, w: &Window, cx: &App) -> Before {
        Before {
            selected: self.groups.get(self.group).map(|group| group.selected),
            zoomed: self.zoomed,
            focus: w.focused(cx),
            inside: match self.active_page() {
                Some((_, page)) => page.read(cx).focus.contains_focused(w, cx),
                None => self
                    .focused_tool(w, cx)
                    .is_none_or(|item| self.docks.edge(&item).is_none()),
            },
        }
    }

    /// Show a change. The selected pane, zoom and the keyboard stay as they
    /// were, unless `focus` is set. Another pane gets the keyboard only if the
    /// selected one closed.
    fn restore(
        &mut self,
        before: Before,
        key: u64,
        focus: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A move within the visible tab takes the pane out for a moment.
        if let Some(group) = self.groups.get_mut(self.group)
            && let Some(selected) = before.selected.filter(|key| group.tree.contains(*key))
        {
            group.selected = selected;
        }
        for group in &mut self.groups {
            group.tree.activate(group.selected);
        }
        if focus {
            self.select_view(key, w, cx);
            return w.activate_window();
        }
        let now = self.groups.get(self.group).map(|group| group.selected);
        if now.is_some() && now == before.selected {
            let tree = &self.groups[self.group].tree;
            self.zoomed = before
                .zoomed
                .filter(|zoomed| self.can_zoom() && tree.visible(*zoomed));
            self.refresh_layout(w, cx);
            self.update_window_events(w, cx);
            return;
        }
        match now.or_else(|| self.tab_with(key).map(|_| key)) {
            Some(key) => self.select_view(key, w, cx),
            // The last tab is gone.
            None => return self.show(w, cx),
        }
        before.return_keyboard(w, cx);
    }

    /// Move a pane inside this window. Nothing changes if it returns an error.
    fn put_pane(
        &mut self,
        pane: u64,
        place: Place,
        focus: bool,
        w: &Window,
        cx: &App,
    ) -> Result<()> {
        let saved = (self.groups.clone(), self.group, self.zoomed);
        let result = self.try_put(pane, place, focus, w, cx);
        if result.is_err() {
            (self.groups, self.group, self.zoomed) = saved;
        }
        result
    }

    /// The visible tab, if people type into this pane of it.
    fn typed_into(&self, pane: u64) -> Option<&Tile> {
        let group = self.groups.get(self.group)?;
        (group.selected == pane).then_some(&group.tree)
    }

    /// The selected pane must not leave the window without the keyboard, unless
    /// nothing else is there to get it.
    fn can_leave(&self, pane: u64, focus: bool) -> Result<()> {
        let last = self.groups.len() == 1 && self.single_tab(pane);
        ensure!(
            focus || last || self.typed_into(pane).is_none(),
            needs_focus()
        );
        Ok(())
    }

    fn try_put(
        &mut self,
        pane: u64,
        place: Place,
        focus: bool,
        w: &Window,
        cx: &App,
    ) -> Result<()> {
        let source = Source::View(pane);
        let anchor = self.anchor(place)?;
        if !focus && let Some(tree) = self.typed_into(pane) {
            // Alone in its tab, it stays selected wherever it goes.
            let stays = match anchor {
                Anchor::Split(dest, ..) | Anchor::Stack(dest) => tree.contains(dest),
                Anchor::Tab => false,
            };
            ensure!(stays || self.single_tab(pane), needs_focus());
        }
        match anchor {
            Anchor::Split(dest, side, size) => {
                ensure!(dest != pane, Failure::usage("Choose another pane."));
                let placement = split(side);
                ensure!(self.room_for_split(dest, placement.0, w), narrow());
                self.relocate(source, Some(dest), Some(placement), cx)
                    .ok_or_else(closed)?;
                if let Some(size) = size {
                    let index = self.tab_with(pane).ok_or_else(closed)?;
                    let mut tree = self.groups[index].tree.clone();
                    let metrics = self.metrics(pane, cx);
                    self.fit(&mut tree, pane, (placement.0, size), None, metrics, cx)?;
                    self.groups[index].tree = tree;
                }
            }
            Anchor::Stack(dest) => {
                ensure!(dest != pane, Failure::usage("Choose another pane."));
                self.relocate(source, Some(dest), None, cx)
                    .ok_or_else(closed)?;
            }
            Anchor::Tab => {
                let index = self.tab_with(pane).ok_or_else(closed)?;
                if self.single_tab(pane) {
                    return Ok(());
                }
                self.relocate(source, None, None, cx).ok_or_else(closed)?;
                // As in the interface, the new tab follows the old one.
                let group = self.groups.pop().unwrap();
                self.groups.insert(index + 1, group);
                if self.group > index {
                    self.group += 1;
                }
            }
        }
        Ok(())
    }

    fn anchor(&self, place: Place) -> Result<Anchor> {
        let exists = |pane: u64| {
            self.tab_with(pane).map(|_| pane).ok_or_else(|| {
                anyhow::Error::from(Failure::missing(format!(
                    "No pane {pane} in the tabs of that window. See pane list."
                )))
            })
        };
        Ok(match place {
            Place::Beside(pane, side, size) => Anchor::Split(exists(pane)?, side, size),
            Place::Stack(pane) => Anchor::Stack(exists(pane)?),
            Place::Tab(tab, side, size) => Anchor::Split(self.selected_in(tab)?, side, size),
            Place::NewTab | Place::NewWindow => Anchor::Tab,
        })
    }

    fn swap_panes(&mut self, a: u64, b: u64, focus: bool) -> Result<()> {
        ensure!(a != b, Failure::usage("Choose another pane."));
        for pane in [a, b] {
            self.tab_with(pane).ok_or_else(|| {
                Failure::missing(format!("No pane {pane} in this window. See pane list."))
            })?;
        }
        ensure!(
            focus
                || self.tab_with(a) == self.tab_with(b)
                || [a, b].iter().all(|pane| self.typed_into(*pane).is_none()),
            needs_focus()
        );
        for group in &mut self.groups {
            group.tree.swap(a, b);
            if !group.tree.contains(group.selected) {
                group.selected = if group.selected == a { b } else { a };
            }
        }
        self.changed("pane.moved", || serde_json::json!({"pane": a}));
        self.changed("pane.moved", || serde_json::json!({"pane": b}));
        Ok(())
    }

    /// Moving these would open a dialog or is not possible.
    fn movable(&self, pane: u64, cx: &App) -> Result<()> {
        self.tab_with(pane).ok_or_else(closed)?;
        if let Some(item) = self.tools.get(&pane) {
            let view = self.docks.panes.get(item).map(|pane| pane.view.read(cx));
            ensure!(
                !self.resume.starts(item)
                    && view.is_none_or(|view| !view.editor_saving() && !view.busy()),
                "Wait for the current operation in this pane to finish."
            );
        }
        if let Some(client) = self.terminal_in(pane) {
            ensure!(
                !client.read(cx).sending(),
                "Wait until the agent in this pane has received the message."
            );
        }
        Ok(())
    }
}

enum Anchor {
    Split(u64, Direction, Option<Size>),
    Stack(u64),
    Tab,
}

fn alone() -> anyhow::Error {
    anyhow!("This tab has only one place for panes. Split it first.")
}

/// Without this, text that the user types would reach another pane.
pub(super) fn needs_focus() -> anyhow::Error {
    Failure::usage(
        "Add --focus to move the pane with the keyboard, because typed text would reach another pane otherwise.",
    )
    .into()
}

fn narrow() -> anyhow::Error {
    anyhow!("The pane is too small to divide. Enlarge it or choose another one.")
}

pub(super) fn split(side: Direction) -> (Axis, bool) {
    match side {
        Direction::Left => (Axis::Across, true),
        Direction::Right => (Axis::Across, false),
        Direction::Up => (Axis::Down, true),
        Direction::Down => (Axis::Down, false),
    }
}

/// `--size` of `pane font`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FontSize {
    Exact(f32),
    More(f32),
}

fn font_size(text: &str) -> Result<FontSize> {
    let number: f32 = text
        .parse()
        .ok()
        .filter(|number: &f32| number.is_finite())
        .ok_or_else(|| Failure::usage("Use a text size such as 14, +1 or -1."))?;
    Ok(if text.starts_with(['+', '-']) {
        FontSize::More(number)
    } else {
        FontSize::Exact(number)
    })
}

impl FontSize {
    fn apply(self, now: f32) -> Result<f32> {
        let next = match self {
            Self::Exact(size) => size,
            Self::More(change) => now + change,
        };
        ensure!(
            (10. ..=32.).contains(&next),
            Failure::usage(format!("Use a text size from 10 to 32, not {next}."))
        );
        Ok(next)
    }
}

fn missing_window(id: u64) -> Failure {
    Failure::missing(format!(
        "No window {id} in this GladTerm process. See window list."
    ))
}

async fn move_to_window(
    this: WeakEntity<Tabs>,
    pane: u64,
    id: u64,
    place: Place,
    focus: bool,
    cx: &mut AsyncWindowContext,
) -> Result<Placed> {
    let (owner, target) = when_free(&this, cx, move |tabs, w, cx| {
        tabs.movable(pane, cx)?;
        let owner = w.window_handle().downcast::<Tabs>().unwrap();
        let target = tabs
            .find_window(id, w, cx)
            .ok_or_else(|| missing_window(id))?;
        tabs.can_leave(pane, focus)?;
        Ok((owner, target))
    })
    .await?;
    target.update(cx, |tabs, w, cx| {
        tabs.free(w, cx)?;
        // Check the place first. The pane must not end up elsewhere.
        let tried = match tabs.anchor(place)? {
            Anchor::Split(dest, side, size) => {
                let (axis, first) = split(side);
                ensure!(tabs.room_for_split(dest, axis, w), narrow());
                let mut tree = tabs.groups[tabs.tab_with(dest).unwrap()].tree.clone();
                let from = owner.read(cx)?;
                let tool = from.tools.contains_key(&pane);
                // Its text keeps its size in the other window.
                let metrics = from.metrics(pane, cx);
                let new = if tool { NEW_TOOL } else { NEW };
                tree.split(dest, new, axis, first);
                if let Some(size) = size {
                    tabs.fit(&mut tree, new, (axis, size), None, metrics, cx)?;
                }
                Some((dest, side, new, tree))
            }
            Anchor::Stack(_) | Anchor::Tab => None,
        };
        let source = owner.update(cx, |from, w, cx| from.before(w, cx))?;
        let before = tabs.before(w, cx);
        let key = tabs
            .receive_group(owner, Source::View(pane), false, w, cx)
            .ok_or_else(|| {
                anyhow!("The pane cannot move now. The other window may already show this tool.")
            })?;
        owner.update(cx, |from, w, cx| {
            source.return_keyboard(w, cx);
            from.update_window_events(w, cx);
        })?;
        // Nothing can fail that was checked above. A new tab is the last resort.
        let placed = match tried {
            Some((dest, side, new, mut tree)) => {
                let place = Place::Beside(dest, side, None);
                tabs.put_pane(key, place, focus, w, cx).map(|()| {
                    // The division that was tried above, now with the real pane.
                    tree.swap(new, key);
                    let index = tabs.tab_with(key).unwrap();
                    tabs.groups[index].tree = tree;
                })
            }
            None if matches!(place, Place::NewTab) => Ok(()),
            None => tabs.put_pane(key, place, focus, w, cx),
        };
        tabs.restore(before, key, focus, w, cx);
        placed?;
        tabs.placed(key, id, cx)
    })?
}

async fn move_to_new_window(
    this: WeakEntity<Tabs>,
    pane: u64,
    focus: bool,
    cx: &mut AsyncWindowContext,
) -> Result<Placed> {
    let (task, before) = when_free(&this, cx, move |tabs, w, cx| {
        tabs.movable(pane, cx)?;
        tabs.can_leave(pane, focus)?;
        let before = tabs.before(w, cx);
        let work = tabs.new_desktop(Open::Move(Source::View(pane), false), focus, w, cx);
        Ok((Tabs::settle(work, cx), before))
    })
    .await?;
    let desktop = task
        .await?
        .ok_or_else(|| anyhow!("The pane cannot move now. Finish editing in it first."))?;
    // Without its last pane, the old window closes.
    let _ = this.update_in(cx, |_, w, cx| before.return_keyboard(w, cx));
    desktop.window.update(cx, |tabs, _, cx| {
        let id = tabs.window_number().unwrap_or_default();
        tabs.placed(desktop.pane.ok_or_else(closed)?, id, cx)
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_size_is_exact_or_a_change_within_the_limits() {
        assert_eq!(font_size("14").unwrap(), FontSize::Exact(14.));
        assert_eq!(font_size("-1.5").unwrap(), FontSize::More(-1.5));
        assert!(font_size("big").is_err() && font_size("inf").is_err());
        assert_eq!(font_size("+2").unwrap().apply(14.).unwrap(), 16.);
        assert!(font_size("+20").unwrap().apply(14.).is_err());
        assert!(font_size("9").unwrap().apply(14.).is_err());
    }
}
