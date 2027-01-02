//! `gladterm tab`. Nothing here opens a dialog, and only `--focus` and the
//! commands that show a tab change the selection.
use super::{Answer, Order, custom_title, pane::needs_focus};
use crate::{
    Access, Mode,
    tabs::{
        LaunchOrigin, Quiet, Tabs, child_window,
        close::all_ended,
        docks::Item,
        layout::Group,
        pane_drag::Source,
        unsaved::{Going, Work},
        windows::{Desktop, Open},
    },
    theme::{ClosePolicy, Preferences},
    views::{Kind, Views},
    wire,
};
use anyhow::{Result, bail, ensure};
use gladterm_control::{
    commands::{
        Code, Failure, FilePath, Nothing,
        tab::{InWindow, TabInfo, TabList, TabPlace, Tool},
    },
    permission::Level,
};
use gpui::{App, Context, Entity, Task, Window};
use serde_json::json;
use std::collections::HashSet;

/// The tabs that a command closes. Panes identify them while it waits.
#[derive(Clone, Copy)]
pub(super) enum Doomed {
    Tab(u64),
    Others(u64),
    Right(u64),
    Window,
}

impl Doomed {
    pub fn of(others: bool, right: bool, pane: u64) -> Result<Self, Failure> {
        match (others, right) {
            (false, false) => Ok(Self::Tab(pane)),
            (true, false) => Ok(Self::Others(pane)),
            (false, true) => Ok(Self::Right(pane)),
            _ => Err(Failure::usage("Choose --others or --right.")),
        }
    }

    fn going(self, keys: &HashSet<u64>) -> Going {
        match self {
            Self::Window => Going::Window,
            _ => Going::Panes(keys.clone()),
        }
    }
}

/// The tab that a command opens again.
#[derive(Clone, Copy)]
enum Again {
    /// A copy of the tab with this pane.
    Copy(u64),
    /// This closed tab, also if another one closes later.
    Closed(u64),
}

/// What the caller accepts to happen.
#[derive(Clone, Copy)]
pub(super) struct Terms {
    pub keep: bool,
    pub end: bool,
    pub discard: bool,
}

pub(super) fn tool_item(tool: Tool) -> Item {
    match tool {
        Tool::Files => Item::Builtin(Kind::Files, 0),
        Tool::Editor => Item::Builtin(Kind::Editor, 0),
        Tool::Git => Item::Builtin(Kind::Git, 0),
        Tool::Sessions => Item::Sessions(0),
    }
    .fresh()
}

fn tool_name(item: &Item) -> Option<Tool> {
    match item {
        Item::Builtin(Kind::Files, _) => Some(Tool::Files),
        Item::Builtin(Kind::Editor, _) => Some(Tool::Editor),
        Item::Builtin(Kind::Git, _) => Some(Tool::Git),
        Item::Sessions(_) => Some(Tool::Sessions),
        _ => None,
    }
}

/// `rename TITLE` or `rename --reset`.
pub(super) fn new_title(title: Option<String>, reset: bool) -> Result<Option<String>> {
    match (title, reset) {
        (None, true) => Ok(None),
        (Some(title), false) => custom_title(&title)?
            .map(Some)
            .ok_or_else(|| Failure::usage("Use --reset for the automatic title.").into()),
        _ => Err(Failure::usage("Use a title or --reset.").into()),
    }
}

fn folder(directory: Option<FilePath>) -> Result<Option<String>> {
    let Some(FilePath(path)) = directory else {
        return Ok(None);
    };
    // The service checks it again. It can hang on a network folder here.
    ensure!(
        std::path::Path::new(&path).is_absolute(),
        Failure::usage("Use an absolute folder.")
    );
    Ok(Some(path))
}

fn number(position: usize) -> Result<usize> {
    if position == 0 {
        return Err(Failure::usage("Positions start at 1.").into());
    }
    Ok(position)
}

fn list(ids: &[u64]) -> String {
    let ids: Vec<_> = ids.iter().map(u64::to_string).collect();
    match ids.as_slice() {
        [id] => format!("Session {id} is"),
        ids => format!("Sessions {} are", ids.join(", ")),
    }
}

impl Tabs {
    pub(super) fn tab_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List {} => Answer::now(TabList {
                window: order.window,
                tabs: (0..self.groups.len())
                    .map(|i| self.tab_info(i, cx))
                    .collect(),
            }),
            InWindow::New {
                agent,
                tool,
                attach,
                watch,
                directory,
                position,
                title,
                argv,
            } => {
                let chosen = [
                    agent.is_some(),
                    tool.is_some(),
                    attach.is_some(),
                    !argv.is_empty(),
                ];
                if chosen.into_iter().filter(|set| *set).count() > 1 {
                    return Err(Failure::usage(
                        "Choose one of --agent, --tool, --attach and a program after --.",
                    )
                    .into());
                }
                if (tool.is_some() || attach.is_some()) && directory.is_some() {
                    return Err(Failure::usage("--directory needs a new terminal.").into());
                }
                if watch && attach.is_none() {
                    return Err(Failure::usage("--watch needs --attach.").into());
                }
                let position = position.map(number).transpose()?;
                let name = title
                    .map(|t| new_title(Some(t), false))
                    .transpose()?
                    .flatten();
                if order.focus || position.is_some() {
                    self.check_free(cx)?;
                }
                if let Some(tool) = tool {
                    let place = self.new_tool_tab(tool, name, position, order, w, cx);
                    return Answer::now(place);
                }
                let mut origin = self.command_origin(order)?;
                if let Some(id) = attach {
                    self.check_attach(order.instance.as_deref(), id, cx)?;
                    origin.instance.clone_from(&order.instance);
                }
                let access = if watch {
                    Access::Watch
                } else {
                    Access::Control
                };
                let input = agent.is_some();
                let quiet = Quiet {
                    origin: Some(origin),
                    agent,
                    argv,
                    cwd: folder(directory)?,
                    attach: attach.map(|id| (id, access)),
                    ..Default::default()
                };
                let allowed = input
                    .then(|| self.permit(order, Level::Input, None, w, cx))
                    .transpose()?;
                let order = order.clone();
                let work = cx.spawn_in(w, async move |tabs, cx| {
                    if let Some(allowed) = allowed {
                        allowed.await?;
                    }
                    // From here on the program exists. Its tab must follow.
                    let work = tabs.update_in(cx, |tabs, w, cx| {
                        let start = tabs.start_quietly(quiet, w, cx);
                        let work = cx.spawn_in(w, async move |tabs, cx| {
                            let (route, session) = start.await?;
                            tabs.update_in(cx, |tabs, w, cx| {
                                // Another command can have attached it meanwhile.
                                if let Some(id) = attach {
                                    tabs.check_attach(Some(&session.instance), id, cx)?;
                                }
                                let key = tabs.insert_quietly(route, session, w, cx);
                                let mut group = Group::new(key);
                                group.name = name;
                                // A dialog that opened meanwhile can refer to a position.
                                let position = position.filter(|_| tabs.check_free(cx).is_ok());
                                tabs.add_tab_quietly(group, position, order.focus, w, cx);
                                tabs.place_of(key, order.window, cx)
                            })?
                        });
                        Self::settle(work, cx)
                    })?;
                    work.await
                });
                Answer::later(work, cx)
            }
            InWindow::Close {
                others,
                right,
                keep,
                end,
                discard,
            } => {
                let pane = order.pane()?;
                let doomed = Doomed::of(others, right, pane)?;
                let terms = Terms { keep, end, discard };
                self.close_quietly(doomed, terms, order, w, cx)
            }
            InWindow::Focus {} => {
                let pane = order.pane()?;
                let index = self.tab_with(pane).ok_or_else(gone)?;
                self.show_tab(self.groups[index].selected, order, w, cx)
            }
            InWindow::Next {} | InWindow::Previous {} => {
                let count = self.groups.len();
                ensure!(count > 0, Failure::missing("This window has no tab."));
                let step = if matches!(request, InWindow::Next {}) {
                    1
                } else {
                    count - 1
                };
                let index = (self.group + step) % count;
                self.show_tab(self.groups[index].selected, order, w, cx)
            }
            InWindow::Last {} => {
                let key = self
                    .last_tab
                    .filter(|key| self.tab_with(*key).is_some_and(|i| i != self.group))
                    .ok_or_else(|| Failure::missing("No other tab was visible before."))?;
                self.show_tab(key, order, w, cx)
            }
            InWindow::Move {
                position,
                left,
                right,
                to_window,
                new_window,
            } => {
                let position = position.map(number).transpose()?;
                let pane = order.pane()?;
                let from = self.tab_with(pane).ok_or_else(gone)?;
                let last = self.groups.len() - 1;
                let to = match (position, left, right, to_window, new_window) {
                    (Some(n), false, false, None, false) => (n - 1).min(last),
                    (None, true, false, None, false) => from.saturating_sub(1),
                    (None, false, true, None, false) => (from + 1).min(last),
                    (position, false, false, Some(window), false) if window != order.window => {
                        return self.move_to_window(pane, window, position, order, w, cx);
                    }
                    (None, false, false, None, true) => {
                        return self.move_to_new_window(pane, order, w, cx);
                    }
                    (_, false, false, Some(_), false) => {
                        return Err(Failure::usage("The tab is already in this window.").into());
                    }
                    _ => {
                        return Err(Failure::usage(
                            "Choose one of --position, --left, --right, --to-window and --new-window.",
                        )
                        .into());
                    }
                };
                self.check_free(cx)?;
                if from != to {
                    self.move_tab(from, to, w, cx);
                }
                if order.focus {
                    self.select_view(self.groups[to].selected, w, cx);
                    w.activate_window();
                }
                Answer::now(self.place_of(pane, order.window, cx)?)
            }
            InWindow::Rename { title, reset } => {
                let index = self.tab_with(order.pane()?).ok_or_else(gone)?;
                self.groups[index].name = new_title(title, reset)?;
                self.tab_renamed(index, w, cx);
                Answer::now(Nothing)
            }
            InWindow::Color { color } => {
                let index = self.tab_with(order.pane()?).ok_or_else(gone)?;
                self.groups[index].color = color;
                cx.notify();
                Answer::now(Nothing)
            }
            InWindow::Duplicate {} => {
                let pane = order.pane()?;
                self.again_command(Again::Copy(pane), order, w, cx)
            }
            InWindow::Reopen {} => {
                // Skip the tabs of other hosts. Only a person reopens those.
                let id = order.reopen.ok_or_else(|| {
                    if !self.closed.has_tabs() {
                        Failure::missing("This window has no closed tab to reopen.")
                    } else {
                        elsewhere()
                    }
                })?;
                self.again_command(Again::Closed(id), order, w, cx)
            }
        }
    }

    /// Open a tab again. Agents need a permission to start other agents.
    fn again_command(
        &mut self,
        again: Again,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let copy = |tabs: &Self, pane, cx: &App| {
            let index = tabs.tab_with(pane).ok_or_else(gone)?;
            tabs.describe_tab(index, None, cx)
                .ok_or_else(|| Failure::missing(crate::tabs::again::NO_COPY))
        };
        let check = move |tabs: &Self, cx: &App| -> Result<bool> {
            tabs.check_free(cx)?;
            let (local, agent) = match again {
                Again::Copy(pane) => copy(tabs, pane, cx)?.traits(true),
                Again::Closed(id) => {
                    let tab = tabs.closed.get(id).ok_or_else(|| {
                        Failure::missing("This tab is open again or was forgotten. See tab list.")
                    })?;
                    tab.traits(false)
                }
            };
            ensure!(local, elsewhere());
            Ok(agent)
        };
        check(self, cx)?;
        let settled = match again {
            Again::Copy(_) => None,
            Again::Closed(id) => self.closed.get(id).map(|tab| tab.settled()),
        };
        let order = order.clone();
        let work = cx.spawn_in(w, async move |tabs, cx| {
            // Only now it is known whether the tab continues an agent.
            if let Some(settled) = settled {
                settled.await;
            }
            let allowed = tabs.update_in(cx, |tabs, w, cx| {
                let agent = check(tabs, cx)?;
                agent
                    .then(|| tabs.permit(&order, Level::Input, None, w, cx))
                    .transpose()
            })??;
            let agent = allowed.is_some();
            if let Some(allowed) = allowed {
                allowed.await?;
            }
            let work = tabs.update_in(cx, |tabs, w, cx| -> Result<_> {
                // An agent can have started or been found there meanwhile.
                ensure!(
                    !check(tabs, cx)? || agent,
                    "The tabs changed meanwhile. Check tab list and try again."
                );
                match again {
                    Again::Copy(pane) => tabs.duplicate_tab(copy(tabs, pane, cx)?, w, cx),
                    Again::Closed(id) => tabs.reopen_tab(id, w, cx),
                }
            })??;
            let key = work.await?;
            tabs.update_in(cx, |tabs, w, cx| {
                if order.focus && tabs.check_free(cx).is_ok() {
                    tabs.select_view(key, w, cx);
                    w.activate_window();
                }
                tabs.place_of(key, order.window, cx)
            })?
        });
        Answer::later(work, cx)
    }

    pub(in crate::tabs) fn tab_info(&self, index: usize, cx: &App) -> TabInfo {
        let group = &self.groups[index];
        let mut panes = Vec::new();
        group.tree.for_each_pane(&mut |key| panes.push(key));
        let sessions = panes
            .iter()
            .filter_map(|key| self.terminal_in(*key))
            .map(|page| page.read(cx))
            .filter(|page| page.route.host().is_none())
            .map(|page| page.view.id)
            .collect();
        TabInfo {
            tab: index + 1,
            title: self.tab_title(index, cx),
            name: group.name.clone(),
            color: group.color,
            active: index == self.group,
            pane: group.selected,
            panes,
            sessions,
            tool: self.tools.get(&group.selected).and_then(tool_name),
        }
    }

    /// The tab with this pane, as the reply of a command.
    pub(super) fn place_of(&self, pane: u64, window: u64, cx: &App) -> Result<TabPlace> {
        let index = self.tab_with(pane).ok_or_else(gone)?;
        let pane = self.groups[index].selected;
        Ok(TabPlace {
            window,
            tab: index + 1,
            pane,
            session: self
                .terminal_in(pane)
                .map(|page| page.read(cx))
                .filter(|page| page.route.host().is_none())
                .map(|page| page.view.id),
            active: index == self.group,
        })
    }

    pub(super) const MENU_OPEN: &str =
        "The window has an open dialog or menu. The user has to finish it first.";

    /// Dialogs, menus and drags refer to positions of tabs. Sending and typing
    /// belong to the selected pane.
    pub(super) fn check_free(&self, cx: &App) -> Result<()> {
        ensure!(
            self.panel.is_none()
                && self.dialog.is_none()
                && self.view_menu.is_none()
                && self.input_menu.is_none()
                && self.drag.is_none(),
            Self::MENU_OPEN
        );
        ensure!(
            self.can_move_view(cx),
            "The user is typing or sending in the selected pane. Try again afterwards."
        );
        Ok(())
    }

    /// Commands start programs on this computer only, beside the caller if it
    /// is in this window.
    pub(super) fn command_origin(&self, order: &Order) -> Result<LaunchOrigin> {
        let mut origin = order.launch.clone();
        if origin.route.host().is_some() && self.primary.host().is_none() {
            // The user looks at a remote tab of a local window.
            origin = LaunchOrigin {
                route: self.primary.clone(),
                instance: self.primary_instance.clone(),
                parent: None,
            };
        }
        if origin.route.host().is_some() {
            return Err(Failure::denied(
                "This window belongs to another host. Use gladterm there or choose another --window.",
            )
            .into());
        }
        Ok(origin)
    }

    /// A window shows a session once. Check it again after connecting, because
    /// another command can have attached it meanwhile.
    pub(super) fn check_attach(&self, instance: Option<&str>, id: u64, cx: &App) -> Result<()> {
        let shown = instance.and_then(|instance| self.pane_showing(instance, id, cx));
        if let Some(pane) = shown {
            bail!("Session {id} is already in pane {pane}. Use pane move.");
        }
        Ok(())
    }

    fn new_tool_tab(
        &mut self,
        tool: Tool,
        name: Option<String>,
        position: Option<usize>,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> TabPlace {
        if tool == Tool::Files {
            self.docks.initial_folder = self.files_folder(cx);
        }
        self.next_key += 1;
        let key = self.next_key;
        self.tools.insert(key, tool_item(tool));
        let mut group = Group::new(key);
        group.name = name;
        self.add_tab_quietly(group, position, order.focus, w, cx);
        self.place_of(key, order.window, cx).expect("the new tab")
    }

    fn show_tab(
        &mut self,
        key: u64,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        self.check_free(cx)?;
        self.select_view(key, w, cx);
        Answer::now(self.place_of(key, order.window, cx)?)
    }

    fn tab_renamed(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        // A dialog shows its own title until it closes.
        if self.panel.is_none() {
            self.title(w, cx);
        }
        self.report_renamed(index, cx);
        cx.notify();
    }

    /// Tell `events` about a new name. Free without a listener.
    pub(in crate::tabs) fn report_renamed(&self, index: usize, cx: &App) {
        self.changed("tab.renamed", || {
            let tab = self.tab_info(index, cx);
            json!({"tab":tab.tab,"pane":tab.pane,"title":tab.title})
        });
    }

    fn move_to_window(
        &mut self,
        pane: u64,
        number: u64,
        position: Option<usize>,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        self.check_free(cx)?;
        let target = self.find_window(number, w, cx).ok_or_else(|| {
            Failure::missing(format!(
                "No window {number} in the same desktop. See window list. Separately started desktops cannot exchange tabs."
            ))
        })?;
        self.check_leaves(pane, order.focus, cx)?;
        let source = w.window_handle().downcast::<Tabs>().unwrap();
        let focus = order.focus;
        let work = cx.spawn(async move |_, cx| {
            target.update(cx, |dest, w, cx| {
                dest.check_free(cx)?;
                let first = dest.groups.is_empty();
                let keyboard = w.focused(cx);
                let key = dest
                    .receive_group(source, Source::View(pane), true, w, cx)
                    .ok_or_else(cannot_move)?;
                let last = dest.groups.len() - 1;
                if let Some(to) = position.map(|n| n - 1).filter(|to| *to < last) {
                    dest.move_tab(last, to, w, cx);
                }
                if focus || first {
                    dest.select_view(key, w, cx);
                    if focus {
                        w.activate_window();
                    } else if let Some(keyboard) = keyboard {
                        w.focus(&keyboard, cx);
                    }
                } else {
                    dest.refresh_layout(w, cx);
                    dest.update_window_events(w, cx);
                }
                dest.place_of(key, number, cx)
            })?
        });
        Answer::later(Self::settle(work, cx), cx)
    }

    fn move_to_new_window(
        &mut self,
        pane: u64,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        self.check_free(cx)?;
        self.check_leaves(pane, order.focus, cx)?;
        let open = Open::Move(Source::View(pane), true);
        let opened = self.new_desktop(open, order.focus, w, cx);
        let work = cx.spawn(async move |_, cx| {
            let Desktop { window, .. } = opened.await?.ok_or_else(cannot_move)?;
            window.update(cx, |dest, _, cx| dest.first_place(cx))?
        });
        Answer::later(Self::settle(work, cx), cx)
    }

    /// The only tab of a new window.
    pub(super) fn first_place(&self, cx: &App) -> Result<TabPlace> {
        let group = self.groups.first().ok_or_else(gone)?;
        let number = self
            .window_number()
            .ok_or_else(|| anyhow::anyhow!("The new window has no number. See window list."))?;
        self.place_of(group.selected, number, cx)
    }

    /// Whether the tab with this pane can go to another window. The visible one
    /// must not leave typed text to another tab, as for `pane move`.
    fn check_leaves(&self, pane: u64, focus: bool, cx: &App) -> Result<()> {
        let index = self.tab_with(pane).ok_or_else(gone)?;
        ensure!(
            focus || index != self.group || self.groups.len() == 1,
            needs_focus()
        );
        self.check_movable(&self.groups[index], cx)
    }

    /// The interface shows a dialog for this. Find it before anything moves.
    fn check_movable(&self, group: &Group, cx: &App) -> Result<()> {
        let mut busy = false;
        group.tree.for_each_pane(&mut |key| {
            busy |= self
                .terminal_in(key)
                .is_some_and(|page| page.read(cx).unconfirmed());
            busy |= self
                .tools
                .get(&key)
                .and_then(|item| self.docks.panes.get(item))
                .is_some_and(|pane| {
                    let views = pane.view.read(cx);
                    views.editor_saving() || views.busy()
                });
        });
        ensure!(
            !busy,
            "The tab is saving, copying or sending. Try again afterwards."
        );
        Ok(())
    }

    pub(super) fn doomed_panes(&self, doomed: Doomed) -> Result<HashSet<u64>> {
        let tab = |pane| self.tab_with(pane).ok_or_else(gone);
        let closes: Box<dyn Fn(usize) -> bool> = match doomed {
            Doomed::Tab(pane) => {
                let tab = tab(pane)?;
                Box::new(move |i| i == tab)
            }
            Doomed::Others(pane) => {
                let tab = tab(pane)?;
                Box::new(move |i| i != tab)
            }
            Doomed::Right(pane) => {
                let tab = tab(pane)?;
                Box::new(move |i| i > tab)
            }
            Doomed::Window => Box::new(|_| true),
        };
        let mut keys = HashSet::new();
        for (index, group) in self.groups.iter().enumerate() {
            if closes(index) {
                group.tree.for_each_pane(&mut |key| {
                    keys.insert(key);
                });
            }
        }
        Ok(keys)
    }

    /// Those of the panes that the request meant which would still close. A tab
    /// that opened meanwhile stays, but no other tab may have got a new pane.
    fn still_doomed(&self, doomed: Doomed, meant: &HashSet<u64>) -> Result<HashSet<u64>> {
        let now = self.doomed_panes(doomed)?;
        let several = matches!(doomed, Doomed::Others(_) | Doomed::Right(_));
        let mut keys = HashSet::new();
        for group in &self.groups {
            let mut panes = Vec::new();
            group.tree.for_each_pane(&mut |key| panes.push(key));
            let known = panes.iter().filter(|key| meant.contains(key)).count();
            if !now.contains(&group.selected) || several && known == 0 {
                continue;
            }
            ensure!(
                known == panes.len(),
                "The tabs changed meanwhile. Check tab list and try again."
            );
            keys.extend(panes);
        }
        Ok(keys)
    }

    fn doomed_editors(&self, doomed: Doomed, keys: &HashSet<u64>) -> Vec<Entity<Views>> {
        if matches!(doomed, Doomed::Window) {
            return self.editors();
        }
        keys.iter()
            .filter_map(|key| self.editor(self.tools.get(key)?))
            .collect()
    }

    fn doomed_message(&self, doomed: Doomed, keys: &HashSet<u64>, cx: &App) -> bool {
        let message = if matches!(doomed, Doomed::Window) {
            self.commit_messages(self.items(), cx)
        } else {
            self.commit_messages(keys.iter().filter_map(|key| self.tools.get(key)), cx)
        };
        message.is_some()
    }

    /// Refuse what the interface would ask about. Returns whether sessions or
    /// unsaved work get lost, which needs a permission.
    fn check_close(
        &self,
        doomed: Doomed,
        keys: &HashSet<u64>,
        terms: Terms,
        cx: &App,
    ) -> Result<bool> {
        if terms.keep && terms.end {
            return Err(Failure::usage("Choose --keep or --end.").into());
        }
        self.check_free(cx)?;
        let whole = matches!(doomed, Doomed::Window);
        let editors = self.doomed_editors(doomed, keys);
        let hosts = self.unsaved_hosts(self.going_items(&doomed.going(keys)), cx);
        ensure!(
            !editors.iter().any(|editor| editor.read(cx).editor_saving())
                && !hosts.iter().any(|view| view.read(cx).saving()),
            "A file is being saved. Try again afterwards."
        );
        // The interface cancels a transfer in Files when the window closes.
        ensure!(
            !whole
                || !self
                    .docks
                    .panes
                    .values()
                    .any(|pane| pane.view.read(cx).busy()),
            "Files is copying or moving something. Try again afterwards."
        );
        let mut live = Vec::new();
        let mut foreign = Vec::new();
        let mut drafts = if whole { self.kept_drafts.len() } else { 0 };
        for (_, page) in self.pages.iter().filter(|(key, _)| keys.contains(key)) {
            let page = page.read(cx);
            ensure!(
                !page.composing(cx) && !page.sending(),
                "The user is typing or sending in session {}. Try again afterwards.",
                page.view.id
            );
            drafts += usize::from(page.conversation.has_draft(cx));
            // The window keeps this one for the next agent in the session.
            let kept = self.kept_draft(&page.view.instance, page.view.id);
            drafts += usize::from(!whole && terms.end && kept);
            if page.view.watching() || matches!(page.mode, Mode::Disconnected) {
                foreign.push(page.view.id);
            } else if page.frame.exit.is_none() {
                live.push(page.view.id);
            }
        }
        live.sort_unstable();
        foreign.sort_unstable();
        if terms.end && !foreign.is_empty() {
            return Err(anyhow::anyhow!(
                "{} only watched or disconnected here and cannot end. Use --keep.",
                list(&foreign)
            ));
        }
        let preferences = cx.global::<Preferences>();
        let policy = if whole {
            preferences.close_window
        } else {
            preferences.close_tab
        };
        if !live.is_empty() && !terms.keep && !terms.end && policy != ClosePolicy::Keep {
            return Err(anyhow::anyhow!(
                "{} still running. Add --keep to leave that in the background or --end to end it.",
                list(&live)
            ));
        }
        let settings = whole
            && (self.unsaved(&Going::Window, cx).iter()).any(|w| matches!(w, Work::Settings(_)));
        let unsaved = self.needs_save(&editors, cx);
        let on_host = !hosts.is_empty();
        let message = self.doomed_message(doomed, keys, cx);
        if !terms.discard {
            ensure!(
                !unsaved,
                "The Editor has unsaved changes. Save them first or add --discard to lose them."
            );
            ensure!(
                !on_host,
                "A file of a host has unsaved changes. Save it first or add --discard to lose them."
            );
            ensure!(
                !settings,
                "Settings has unsaved edits. Save or cancel them there first or add --discard to lose them."
            );
            ensure!(
                !message,
                "Git has a commit message that is not used. Commit it first or add --discard to lose it."
            );
            ensure!(
                drafts == 0,
                "{drafts} unsent message drafts would be lost. Add --discard to lose them."
            );
        }
        Ok(terms.end || unsaved || on_host || settings || message || drafts > 0)
    }

    /// Close tabs or the whole window without any question in the window.
    pub(super) fn close_quietly(
        &mut self,
        doomed: Doomed,
        terms: Terms,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let keys = self.still_doomed(doomed, &order.doomed)?;
        let loses = self.check_close(doomed, &keys, terms, cx)?;
        // The options of the command cover only this.
        let agreed = self.unsaved(&doomed.going(&keys), cx);
        // The question names the terminal of a single tab.
        let local = |pane: &u64| {
            self.terminal_in(*pane)
                .is_some_and(|page| page.read(cx).route.host().is_none())
        };
        let named = match doomed {
            Doomed::Tab(pane) => Some(pane).filter(local),
            _ => None,
        };
        let allowed = loses
            .then(|| self.permit(order, Level::Manage, named, w, cx))
            .transpose()?;
        let work = cx.spawn_in(w, async move |tabs, cx| {
            if let Some(allowed) = allowed {
                allowed.await?;
            }
            if terms.end {
                let agents = tabs.update(cx, |tabs, cx| tabs.read_closing_agents(&keys, cx))?;
                agents.await;
            }
            let work = tabs.update_in(cx, |tabs, w, cx| -> Result<_> {
                // The user can have changed something in the meantime.
                let keys = tabs.still_doomed(doomed, &keys)?;
                let more = tabs.check_close(doomed, &keys, terms, cx)? && !loses
                    || tabs.unsaved_since(&agreed, &doomed.going(&keys), cx);
                ensure!(
                    !more,
                    "The tabs changed meanwhile. Check tab list and try again."
                );
                let work = tabs.close_checked(doomed, keys, agreed, terms, w, cx);
                Ok(Self::settle(work, cx))
            })??;
            work.await
        });
        Answer::later(work, cx)
    }

    /// Whether the user went on working on what closes.
    fn changed_since(
        &self,
        doomed: Doomed,
        keys: &HashSet<u64>,
        agreed: &[Work],
        cx: &mut Context<Self>,
    ) -> Result<(), Failure> {
        let mut editors = self.doomed_editors(doomed, keys).into_iter();
        let mut pages = self.pages.iter().filter(|(key, _)| keys.contains(key));
        let changed = self.unsaved_since(agreed, &doomed.going(keys), cx)
            || pages.any(|(_, page)| {
                let page = page.read(cx);
                page.handoff.is_some() || page.composing(cx) || page.sending()
            })
            || editors.any(|editor| editor.read(cx).editor_saving())
            || matches!(doomed, Doomed::Window)
                && (self.search_saving(cx)
                    || self.panes(cx).iter().any(|(key, _)| !keys.contains(key))
                    || self.docks.panes.values().any(|p| p.view.read(cx).busy()));
        if changed {
            return Err(Failure::new(
                Code::Failed,
                "The user changed or is saving something there. It stays open.",
            ));
        }
        Ok(())
    }

    fn close_checked(
        &mut self,
        doomed: Doomed,
        keys: HashSet<u64>,
        agreed: Vec<Work>,
        terms: Terms,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<Nothing>> {
        let ending = terms
            .end
            .then(|| self.end_panes(&keys, wire::End::Explicit, cx));
        cx.spawn_in(w, async move |tabs, cx| {
            let (ended, mut failed) = match ending {
                Some(ending) => ending.await,
                None => Default::default(),
            };
            let save = tabs.update_in(cx, |tabs, w, cx| -> Result<_> {
                // The user can go on working while the sessions end.
                let changed = tabs.changed_since(doomed, &keys, &agreed, cx);
                let writing = tabs.panes_with_new_work(&ended, &agreed, cx);
                tabs.forget_ended(&ended, cx);
                if let Err(e) = changed {
                    failed.push(e);
                }
                if !failed.is_empty() {
                    let ended = &ended - &writing;
                    if !ended.is_empty() {
                        tabs.drop_panes(&ended, w, cx);
                    }
                    return all_ended(&failed).map(|()| None).map_err(Into::into);
                }
                if matches!(doomed, Doomed::Window) {
                    // Keep the split tree for the saved layout, like the interface.
                    return Ok(Some((tabs.panes(cx), tabs.save_closing(w, cx))));
                }
                tabs.drop_panes(&keys, w, cx);
                Ok(None)
            })??;
            if let Some((panes, save)) = save {
                save.await?;
                tabs.update_in(cx, |tabs, w, cx| -> Result<_> {
                    // And while the layout is saved.
                    tabs.changed_since(doomed, &keys, &agreed, cx)?;
                    ensure!(
                        tabs.panes(cx).is_subset(&panes),
                        "The tabs changed meanwhile. Check tab list and try again."
                    );
                    Self::remove_soon(w, cx);
                    Ok(())
                })??;
            }
            Ok(Nothing)
        })
    }

    /// Remove panes and leave the keyboard where it is, unless it was in them.
    fn drop_panes(&mut self, keys: &HashSet<u64>, w: &mut Window, cx: &mut Context<Self>) {
        let dialog = self.panel.is_some();
        let visible = self
            .groups
            .get(self.group)
            .is_some_and(|group| keys.contains(&group.selected));
        let typing = self.pages.iter().any(|(key, page)| {
            let page = page.read(cx);
            // Until a new tab is drawn, only the handles that it starts with tell.
            keys.contains(key)
                && (page.focus.contains_focused(w, cx)
                    || page.focus.is_focused(w)
                    || page.conversation.text_focused(w, cx))
        }) || self
            .focused_views(w, cx)
            .and_then(|view| self.tool_id(&self.editor_item(&view)?))
            .is_some_and(|key| keys.contains(&key));
        self.remember_closed(keys, cx);
        self.remove_pages(keys, w, cx);
        // Only now, as the dialog or menu of a closed tab gives it away.
        let keyboard = w.focused(cx).filter(|_| !typing);
        if self.panel.is_none() && (visible || dialog) {
            self.show(w, cx);
            if let Some(keyboard) = keyboard {
                w.focus(&keyboard, cx);
            }
        } else {
            self.refresh_layout(w, cx);
            self.update_window_events(w, cx);
        }
    }

    /// Close the window after the caller has its answer. The last window also
    /// ends the process, but its view ends now and takes no more text.
    fn remove_soon(w: &mut Window, cx: &mut Context<Self>) {
        let windows = cx.windows();
        if windows.iter().filter_map(|h| h.downcast::<Tabs>()).count() > 1 {
            return w.remove_window();
        }
        child_window::blank(w, cx);
        cx.spawn_in(w, async move |_, cx| {
            async_io::Timer::after(std::time::Duration::from_millis(100)).await;
            let _ = cx.update(|w, _| w.remove_window());
        })
        .detach();
    }
}

fn gone() -> Failure {
    Failure::missing("The tab was closed. See tab list.")
}

fn elsewhere() -> Failure {
    Failure::denied("This tab belongs to another host. Open it in the window.")
}

fn cannot_move() -> Failure {
    Failure::new(
        gladterm_control::commands::Code::Failed,
        "The tab could not move. One of the windows is busy or already has the same tool.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_or_reset_but_never_an_empty_title() {
        assert_eq!(
            new_title(Some(" Build ".into()), false).unwrap().as_deref(),
            Some("Build")
        );
        assert_eq!(new_title(None, true).unwrap(), None);
        for (title, reset) in [
            (None, false),
            (Some("a".to_owned()), true),
            (Some("  ".to_owned()), false),
            (Some("a\nb".to_owned()), false),
        ] {
            assert!(new_title(title, reset).is_err());
        }
    }

    #[test]
    fn running_sessions_are_named_in_the_error() {
        assert_eq!(list(&[4]), "Session 4 is");
        assert_eq!(list(&[4, 9]), "Sessions 4, 9 are");
    }
}
