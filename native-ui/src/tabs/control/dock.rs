//! `gladterm dock`
use super::{Answer, Order, pane::needs_focus, split as placement};
use crate::tabs::{
    Placement, Tabs,
    docks::{EDGES, Item, Side, Spot},
    layout::Axis,
    windows::{Desktop, Open},
};
use anyhow::{Result, bail, ensure};
use gladterm_control::{
    Direction,
    commands::{
        Code, Failure, Nothing,
        dock::{self, DockList, InWindow, Place, Tool},
    },
    permission::Level,
};
use gpui::{App, AppContext, Context, Window, WindowHandle};

impl From<dock::Side> for Side {
    fn from(side: dock::Side) -> Self {
        match side {
            dock::Side::Left => Self::Left,
            dock::Side::Right => Self::Right,
            dock::Side::Bottom => Self::Bottom,
        }
    }
}

fn axis(direction: Direction) -> (Axis, bool) {
    match placement(direction) {
        Placement::Split(axis, before) => (axis, before),
        _ => unreachable!(),
    }
}

/// The options of `new` and `move`.
struct Goal {
    to: Place,
    split: Option<Direction>,
    beside: Option<String>,
    position: Option<usize>,
    focus: bool,
}

impl Goal {
    fn check(&self) -> Result<(), Failure> {
        if self.position == Some(0) {
            return Err(Failure::usage("Positions start at 1."));
        }
        if matches!(self.to, Place::Window)
            && (self.split.is_some() || self.beside.is_some() || self.position.is_some())
        {
            return Err(Failure::usage(
                "A new window has nothing to join or split. Leave out --split, --beside and --position.",
            ));
        }
        Ok(())
    }
}

impl Tabs {
    pub(super) fn dock_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List {} => Answer::now(DockList {
                window: order.window,
                docks: EDGES.map(|side| self.dock_info(order.window, side)).into(),
                views: self.view_infos(order.window, cx),
            }),
            InWindow::Show { view } => self.show_dock_view(&view, order, w, cx),
            InWindow::New {
                tool,
                to,
                split,
                beside,
            } => {
                let item = match tool {
                    Tool::Files => Item::Builtin(crate::views::Kind::Files, 0),
                    Tool::Editor => Item::Builtin(crate::views::Kind::Editor, 0),
                    Tool::Git => Item::Builtin(crate::views::Kind::Git, 0),
                    Tool::Sessions => Item::Sessions(0),
                }
                .fresh();
                let goal = Goal {
                    to: to.unwrap_or(Place::Left),
                    split,
                    beside,
                    position: None,
                    focus: order.focus,
                };
                goal.check()?;
                if matches!(goal.to, Place::Window) {
                    return self.view_window(Open::Tool(item.clone()), item, order, w, cx);
                }
                self.quietly(order.focus, w, cx, |tabs, w, cx| {
                    tabs.reach(&item, &goal, order.caller.or(order.selected), w, cx)
                })?;
                Answer::now(self.view_info(order.window, &item, cx))
            }
            InWindow::Hide { target } => {
                let items = match dock::Side::named(&target) {
                    Some(side) => self.dock_items(side.into()),
                    None => vec![self.view_named(&target)?],
                };
                if items.is_empty() {
                    return Err(Failure::missing(format!("The {target} dock is empty.")).into());
                }
                self.quietly(false, w, cx, |tabs, w, cx| tabs.close_views(&items, w, cx))?;
                Answer::now(Nothing)
            }
            InWindow::Toggle { view } => {
                let open = self.view_named(&view);
                match open {
                    Ok(item) if self.tool_visible(&item) => {
                        self.quietly(false, w, cx, |tabs, w, cx| {
                            tabs.close_views(std::slice::from_ref(&item), w, cx)
                        })?;
                        Answer::now(self.view_info(order.window, &item, cx))
                    }
                    _ => self.show_dock_view(&view, order, w, cx),
                }
            }
            InWindow::Move {
                view,
                to,
                split,
                beside,
                position,
                to_window,
            } => {
                let item = self.view_named(&view)?;
                let goal = Goal {
                    to,
                    split,
                    beside,
                    position,
                    focus: order.focus,
                };
                goal.check()?;
                let dest = match to_window {
                    Some(number) if number != order.window => {
                        ensure!(
                            !matches!(goal.to, Place::Window),
                            Failure::usage(
                                "Use left, right, bottom or tab with --to-window, or window without it."
                            )
                        );
                        Some(self.find_window(number, w, cx).ok_or_else(|| {
                            Failure::missing(format!("No window {number}. See window list."))
                        })?)
                    }
                    _ => None,
                };
                if let Some(dest) = dest {
                    return self.send_view(item, dest, goal, order, w, cx);
                }
                if matches!(goal.to, Place::Window) {
                    self.arrangeable(cx)?;
                    self.check_idle_view(&item, cx)?;
                    self.check_typing(&item, false, order.focus, w, cx)?;
                    let open = Open::Move(self.view_source(&item), false);
                    return self.view_window(open, item, order, w, cx);
                }
                self.quietly(order.focus, w, cx, |tabs, w, cx| {
                    tabs.reach(&item, &goal, order.caller.or(order.selected), w, cx)
                })?;
                Answer::now(self.view_info(order.window, &item, cx))
            }
            InWindow::Pin { view, side } => {
                let item = self.view_named(&view)?;
                let keeps = self.focused_tool(w, cx).is_some();
                self.check_typing(&item, keeps, order.focus, w, cx)?;
                self.quietly(order.focus, w, cx, |tabs, w, cx| {
                    tabs.pin_view(&item, side.map(Into::into), w, cx)
                })?;
                Answer::now(self.view_info(order.window, &item, cx))
            }
            InWindow::Unpin { view } => {
                let item = self.view_named(&view)?;
                self.quietly(order.focus, w, cx, |tabs, w, cx| {
                    tabs.unpin_view(&item, w, cx)
                })?;
                Answer::now(self.view_info(order.window, &item, cx))
            }
            InWindow::Resize {
                target,
                size,
                by,
                percent,
                reset,
            } => {
                let given = [size.is_some(), by.is_some(), percent.is_some(), reset];
                if given.into_iter().filter(|set| *set).count() != 1 {
                    return Err(
                        Failure::usage("Use one of --size, --by, --percent and --reset.").into(),
                    );
                }
                if percent.is_some_and(|n| !(0. ..=100.).contains(&n)) {
                    return Err(Failure::usage("Use a percentage from 0 to 100.").into());
                }
                let side = if let Some(side) = dock::Side::named(&target) {
                    let side = Side::from(side);
                    let window = crate::tabs::layout::Rect::from_window(w.viewport_size())
                        .length(side.axis());
                    let size = size
                        .or(by.map(|by| self.dock_info(order.window, side).size + by))
                        .or(percent.map(|n| window * n / 100.))
                        .unwrap_or_else(|| self.usual_dock_size(side));
                    self.resize_dock(side, size, w, cx)?;
                    side
                } else {
                    let item = self.view_named(&target)?;
                    if size.is_some() || by.is_some() {
                        return Err(Failure::usage(
                            "Use --percent or --reset for a view in a split dock.",
                        )
                        .into());
                    }
                    self.resize_stack(&item, percent.unwrap_or(50.) / 100., w, cx)?
                };
                Answer::now(self.dock_info(order.window, side))
            }
            InWindow::Balance { side } => {
                let side = side.into();
                self.balance_dock(side, w, cx)?;
                Answer::now(self.dock_info(order.window, side))
            }
            InWindow::Sidebar {} => {
                self.quietly(order.focus, w, cx, |tabs, w, cx| {
                    tabs.add_sidebar(w, cx);
                    Ok(())
                })?;
                Answer::now(self.dock_info(order.window, Side::Left))
            }
        }
    }

    fn show_dock_view(
        &mut self,
        name: &str,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let item = match self.view_to_show(name) {
            Ok(item) => item,
            Err(e) => match name.strip_prefix("plugin:") {
                Some(plugin) => return self.show_plugin(plugin.to_owned(), order, w, cx),
                None => return Err(e),
            },
        };
        self.quietly(order.focus, w, cx, |tabs, w, cx| {
            tabs.open_tool(item.clone(), w, cx);
            Ok(())
        })?;
        Answer::now(self.view_info(order.window, &item, cx))
    }

    /// Opening a plugin view runs its script.
    fn show_plugin(
        &mut self,
        name: String,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let permit = self.permit(order, Level::Input, None, w, cx)?;
        let (focus, window) = (order.focus, order.window);
        let find = cx.background_spawn(async { crate::dock_plugin::discover() });
        let docked = crate::packages::docked(cx).contains(&name);
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let views = find.await?;
            let view = views.into_iter().find(|(other, _)| *other == name);
            let path = view.map(|(_, path)| path);
            if path.is_none() && !docked {
                bail!(Failure::missing(format!("No plugin view {name:?}.")));
            }
            permit.await?;
            tabs.update_in(cx, |tabs, w, cx| {
                tabs.quietly(focus, w, cx, |tabs, w, cx| {
                    tabs.open_plugin_view(name.clone(), path, w, cx);
                    Ok(())
                })?;
                Ok(tabs.view_info(window, &Item::Plugin(name), cx))
            })?
        });
        Answer::later(work, cx)
    }

    /// Refuse to take a view away from the keyboard, as `pane move` does. `keeps`
    /// says that the view still has it afterwards.
    fn check_typing(
        &self,
        item: &Item,
        keeps: bool,
        focus: bool,
        w: &Window,
        cx: &App,
    ) -> Result<()> {
        if focus || keeps {
            return Ok(());
        }
        let own = self.tool_id(item);
        let selected = self.groups.get(self.group).map(|group| group.selected);
        let typed =
            own.is_some() && own == selected || self.focused_tool(w, cx).as_ref() == Some(item);
        // Without another pane nothing else can get the text.
        let alone = match own {
            Some(pane) => self.groups.len() == 1 && self.single_tab(pane),
            None => self.groups.is_empty(),
        };
        ensure!(!typed || alone, needs_focus());
        Ok(())
    }

    /// Put a view into this window as the options say.
    fn reach(
        &mut self,
        item: &Item,
        goal: &Goal,
        caller: Option<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let split = goal.split.map(axis);
        let side = match goal.to {
            Place::Left => Side::Left,
            Place::Right => Side::Right,
            Place::Bottom => Side::Bottom,
            Place::Tab | Place::Window => {
                let target = match &goal.beside {
                    Some(name) => Some(self.pane_named(name)?),
                    None if split.is_some() => {
                        let own = self.tool_id(item);
                        let selected = self.groups.get(self.group).map(|group| group.selected);
                        let pane = caller.or(selected).filter(|pane| Some(*pane) != own);
                        Some(pane.ok_or_else(|| {
                            Failure::usage("Choose the pane to split with --beside N.")
                        })?)
                    }
                    None => None,
                };
                // A view from a dock can end up in a tab that nobody sees.
                let visible = |pane| self.tab_with(pane) == Some(self.group);
                let keeps =
                    self.tool_id(item).is_some() || split.is_some() && target.is_some_and(visible);
                self.check_typing(item, keeps, goal.focus, w, cx)?;
                return self.put_view(item, Spot::Tab(target, split), goal.position, w, cx);
            }
        };
        let target = goal
            .beside
            .as_deref()
            .map(|name| self.view_named(name))
            .transpose()?;
        // Files, Editor and Sessions take their keyboard focus along.
        let keeps = self.focused_tool(w, cx).is_some();
        self.check_typing(item, keeps, goal.focus, w, cx)?;
        self.put_view(item, Spot::Dock(side, target, split), goal.position, w, cx)
    }

    /// A pane by its number or by the name of the view in it.
    fn pane_named(&self, name: &str) -> Result<u64> {
        if let Ok(pane) = name.parse() {
            return self
                .tab_with(pane)
                .map(|_| pane)
                .ok_or_else(|| Failure::missing(format!("No pane {pane}. See pane list.")).into());
        }
        let item = self.view_named(name)?;
        self.tool_id(&item).ok_or_else(|| {
            Failure::usage(format!("{name} is in a dock. Choose a pane in a tab.")).into()
        })
    }

    /// Move a view to an open window. The two windows update one after the other.
    fn send_view(
        &mut self,
        item: Item,
        dest: WindowHandle<Tabs>,
        goal: Goal,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        self.arrangeable(cx)?;
        self.check_idle_view(&item, cx)?;
        self.check_typing(&item, false, order.focus, w, cx)?;
        let owner = w.window_handle().downcast::<Tabs>().unwrap();
        let source = self.view_source(&item);
        let focus = order.focus;
        let work = cx.spawn(async move |_, cx| {
            dest.update(cx, |dest, w, cx| {
                let landed = dest.quietly(focus, w, cx, |dest, w, cx| {
                    // Look for the target first. Otherwise a wrong one leaves the
                    // view in a tab of the other window.
                    if let Some(name) = &goal.beside {
                        match goal.to {
                            Place::Tab => drop(dest.pane_named(name)?),
                            _ => drop(dest.view_named(name)?),
                        }
                    }
                    let key = dest
                        .receive_group(owner, source, false, w, cx)
                        .ok_or_else(|| {
                            Failure::new(
                                Code::Failed,
                                "The view did not move. It is busy, was closed or is already open there.",
                            )
                        })?;
                    let item = dest.tools[&key].clone();
                    if !matches!(goal.to, Place::Tab) || goal.beside.is_some() || goal.split.is_some()
                    {
                        dest.reach(&item, &goal, None, w, cx).map_err(|e| {
                            Failure::new(
                                Code::Failed,
                                format!("{e} The view now has a tab of its own in the other window."),
                            )
                        })?;
                    } else {
                        dest.select_view(key, w, cx);
                    }
                    Ok(item)
                })?;
                if focus {
                    w.activate_window();
                }
                let window = dest.window_number().unwrap_or_default();
                Ok(dest.view_info(window, &landed, cx))
            })?
        });
        Answer::later(work, cx)
    }

    fn view_window(
        &mut self,
        open: Open,
        item: Item,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let window = self.new_desktop(open, order.focus, w, cx);
        // A caller that leaves must not leave an empty window behind.
        let window = Self::settle(window, cx);
        let work = cx.spawn(async move |_, cx| {
            let Some(Desktop { window, .. }) = window.await? else {
                bail!("The view did not move. Finish what is open in its window and try again.");
            };
            window.update(cx, |tabs, _, cx| {
                // Sessions gets a new number if another window had the same.
                let moved = tabs.tools.values().next().cloned().unwrap_or(item);
                tabs.view_info(tabs.window_number().unwrap_or_default(), &moved, cx)
            })
        });
        Answer::later(work, cx)
    }

    fn view_source(&self, item: &Item) -> crate::tabs::pane_drag::Source {
        use crate::tabs::pane_drag::Source;
        self.tool_id(item)
            .map_or_else(|| Source::Pinned(item.clone()), Source::View)
    }
}
