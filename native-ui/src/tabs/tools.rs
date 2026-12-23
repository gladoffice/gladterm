//! The Tools menu. Hovering over its button shows a preview that leaves focus
//! alone. A click or shortcut opens the same menu with the keyboard in it.
use super::{Action, Tabs, launcher::Launcher, toolbar::Content};
use crate::{
    context_menu::{MENU_MARGIN, Panel, menu_row, popup},
    i18n::tr,
    platform::{files::Place, portal},
    theme::{Preferences, Theme, ui_width},
};
use gladterm_control::Action as Cmd;
use gpui::{
    App, Bounds, Context, Div, EntityId, KeyDownEvent, Modifiers, MouseDownEvent, Pixels, Point,
    Role, ScrollHandle, SharedString, Stateful, Task, Window, anchored, deferred, div, point,
    prelude::*, px, rgb,
};
use std::{cell::Cell, rc::Rc, time::Duration};

const LEVELS: usize = 3;
pub(super) const BUSY: &str = "Another screenshot is in progress. Finish or cancel it first.";
const GAP: Pixels = px(6.);

#[derive(Default)]
pub(super) struct Button {
    bounds: Rc<Cell<Bounds<Pixels>>>,
    // A click that closed the menu must not hover it open again.
    dismissed: bool,
    // One dialog from the desktop, or one export, at a time.
    pub(super) busy: bool,
}

/// The menu while it is only a preview.
#[derive(Default)]
pub(super) struct Hover {
    pub(super) menu: Option<Menu>,
    over_button: bool,
    transition: Option<Task<()>>,
}

pub(super) struct Menu {
    rows: Vec<Row>,
    // The parent row of each open submenu, from the outside in.
    open: Vec<usize>,
    cursor: [Option<usize>; LEVELS],
    level: usize,
    scroll: [ScrollHandle; LEVELS],
    over: Option<usize>,
    pending: Option<Task<()>>,
}

struct Row {
    label: SharedString,
    shortcut: String,
    note: Option<&'static str>,
    view: Option<EntityId>,
    divider: bool,
    kind: RowKind,
}

enum RowKind {
    Command(Action),
    Submenu(Vec<Row>),
}

enum Key {
    Run(Action),
    Close,
    Stay,
}

impl Row {
    fn new(label: impl Into<SharedString>, shortcut: String, kind: RowKind) -> Self {
        Self {
            label: label.into(),
            shortcut,
            note: None,
            view: None,
            divider: false,
            kind,
        }
    }

    fn children(&self) -> Option<&[Row]> {
        match &self.kind {
            RowKind::Submenu(rows) => Some(rows),
            RowKind::Command(_) => None,
        }
    }
}

/// Is the pointer on its way to a submenu? It may cross other rows diagonally.
fn heading_to(menu: Bounds<Pixels>, from: Point<Pixels>, to: Point<Pixels>) -> bool {
    let edge = if from.x < menu.left() {
        menu.left()
    } else if from.x > menu.right() {
        menu.right()
    } else {
        return false;
    };
    let progress = (to.x - from.x) / (edge - from.x);
    if progress < 0.02 {
        return false;
    }
    let arrival = from.y + (to.y - from.y) / progress;
    arrival >= menu.top() - px(24.) && arrival <= menu.bottom() + px(24.)
}

impl Menu {
    fn new(rows: Vec<Row>) -> Self {
        Self {
            rows,
            open: vec![],
            cursor: [None; LEVELS],
            level: 0,
            scroll: Default::default(),
            over: None,
            pending: None,
        }
    }

    fn rows(&self, level: usize) -> &[Row] {
        self.open[..level].iter().fold(&self.rows, |rows, &i| {
            rows[i].children().unwrap_or_default()
        })
    }

    fn move_to(&mut self, level: usize, i: usize) {
        self.level = level;
        for (cursor, &parent) in self.cursor.iter_mut().zip(&self.open[..level]) {
            *cursor = Some(parent);
        }
        self.cursor[level] = Some(i);
        self.cursor[level + 1..].fill(None);
    }

    fn open_at(&mut self, level: usize, i: usize) {
        self.open.truncate(level);
        if self.rows(level)[i].children().is_some() {
            self.open.push(i);
            self.scroll[level + 1] = ScrollHandle::new();
        }
    }

    fn contains(&self, at: Point<Pixels>) -> bool {
        self.scroll[..=self.open.len()]
            .iter()
            .any(|panel| panel.bounds().contains(&at))
    }

    fn heading_deeper(&self, level: usize, from: Point<Pixels>, to: Point<Pixels>) -> bool {
        self.open.len() > level && heading_to(self.scroll[level + 1].bounds(), from, to)
    }

    fn key(&mut self, e: &KeyDownEvent) -> Key {
        let key = e.keystroke.key.as_str();
        if e.keystroke.modifiers != Modifiers::default()
            || e.is_held && !matches!(key, "up" | "down")
        {
            return Key::Stay;
        }
        self.pending = None;
        let level = self.level;
        let n = self.rows(level).len();
        let cursor = self.cursor[level];
        match (key, cursor) {
            ("escape" | "left", _) if level > 0 => {
                self.open.truncate(level - 1);
                self.level -= 1;
            }
            ("escape", _) => return Key::Close,
            ("enter" | "right", Some(i)) => match &self.rows(level)[i].kind {
                RowKind::Submenu(_) => {
                    self.open_at(level, i);
                    self.move_to(level + 1, 0);
                }
                RowKind::Command(action) if key == "enter" => return Key::Run(action.clone()),
                RowKind::Command(_) => {}
            },
            ("up" | "down" | "home" | "end", _) => {
                let i = match (key, cursor) {
                    ("down", Some(i)) => (i + 1) % n,
                    ("up", Some(i)) => (i + n - 1) % n,
                    ("up" | "end", _) => n - 1,
                    _ => 0,
                };
                self.open.truncate(level);
                self.move_to(level, i);
                self.scroll[level].scroll_to_item(i);
            }
            _ => {}
        }
        Key::Stay
    }
}

/// Place a submenu beside its row. Without room on either side it goes below,
/// so the row and its chevron stay visible.
#[derive(IntoElement)]
struct Flyout {
    panel: Panel,
    parent: ScrollHandle,
    row: usize,
}

impl RenderOnce for Flyout {
    fn render(self, w: &mut Window, _: &mut App) -> impl IntoElement {
        let menu = self.parent.bounds();
        let row = self.parent.bounds_for_item(self.row).unwrap_or(menu);
        let row = row + point(px(0.), self.parent.offset().y);
        let width = self.panel.width;
        let right = menu.right() + GAP;
        let left = menu.left() - GAP - width;
        let at = if right + width + MENU_MARGIN <= w.viewport_size().width {
            point(right, row.top() - px(4.))
        } else if left >= MENU_MARGIN {
            point(left, row.top() - px(4.))
        } else {
            point(menu.left() + px(24.), row.bottom() + px(2.))
        };
        anchored()
            .position(at)
            .snap_to_window_with_margin(MENU_MARGIN)
            .child(self.panel)
    }
}

/// The folder for screenshots from Settings.
pub(super) fn usual_place(cx: &App) -> Place {
    Place::Folder(cx.global::<Preferences>().screenshot_folder.clone())
}

impl Tabs {
    fn tools_rows(&self, w: &Window, cx: &App) -> Vec<Row> {
        let command = |label, cmd: Cmd| {
            Row::new(
                tr(label),
                self.keys.label(cmd),
                RowKind::Command(Action::Run(cmd)),
            )
        };
        let mut shots = vec![command("Select an area", Cmd::ScreenshotArea)];
        let exports = self.exports(w, cx);
        if !exports.is_empty() {
            shots.push(Row::new(
                tr("All scrollback"),
                self.keys.label(Cmd::ScreenshotAll),
                RowKind::Submenu(exports),
            ));
        }
        shots.push(Row {
            note: Some("Experimental"),
            ..command("Scroll select", Cmd::ScreenshotScroll)
        });
        vec![
            Row::new(
                tr("Screenshot"),
                self.keys.label(Cmd::ScreenshotArea),
                RowKind::Submenu(shots),
            ),
            command("Pick a color", Cmd::PickColor),
        ]
    }

    /// Every view that can save its whole content: the current one, then the
    /// other terminals in tab order, then Editor and Git views.
    fn exports(&self, w: &Window, cx: &App) -> Vec<Row> {
        let row = |id, title: SharedString| Row {
            view: Some(id),
            ..Row::new(title, String::new(), RowKind::Command(Action::Capture(id)))
        };
        let mut terminals = vec![];
        for group in &self.groups {
            let members = || {
                self.pages
                    .iter()
                    .filter(|(key, _)| group.tree.contains(*key))
            };
            let split = members().count() > 1;
            for (key, page) in members().filter(|(_, page)| page.read(cx).can_capture()) {
                let header = self.view_header(*key, cx);
                let title = match &group.name {
                    Some(name) if split => format!("{name} · {}", header.default_title()),
                    _ => header.tab_title(group),
                };
                terminals.push(row(page.entity_id(), title.into()));
            }
        }
        let mut tools: Vec<_> = self
            .docks
            .panes
            .values()
            .filter_map(|p| Some(row(p.view.entity_id(), p.view.read(cx).capture_title(cx)?)))
            .collect();
        tools.sort_by(|a, b| a.label.cmp(&b.label));
        let current = self.current_view(w, cx);
        let mut rows = vec![];
        for list in [&mut terminals, &mut tools] {
            if let Some(i) = list.iter().position(|row| row.view == current) {
                rows.push(list.remove(i));
            }
        }
        for mut list in [terminals, tools] {
            if let Some(first) = list.first_mut() {
                first.divider = !rows.is_empty();
            }
            rows.append(&mut list);
        }
        rows
    }

    /// The view with the keyboard. The selected tab stands in for a terminal,
    /// menu or dialog that holds focus itself.
    fn current_view(&self, w: &Window, cx: &App) -> Option<EntityId> {
        if let Some(view) = self.focused_views(w, cx) {
            return Some(view.entity_id());
        }
        let key = self.groups.get(self.group)?.selected;
        match self.tools.get(&key) {
            Some(item) => self.docks.panes.get(item).map(|p| p.view.entity_id()),
            None => Some(self.pages[self.index(key)].1.entity_id()),
        }
    }

    pub(super) fn capture_current(
        &mut self,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        let view = self
            .current_view(w, cx)
            .filter(|&id| self.can_capture(id, cx))
            .ok_or("This view has nothing to save.")?;
        if self.tools_button.busy {
            return Err(BUSY);
        }
        self.capture_view(view, cx);
        Ok(())
    }

    pub(super) fn can_capture(&self, id: EntityId, cx: &App) -> bool {
        self.pages
            .iter()
            .any(|(_, page)| page.entity_id() == id && page.read(cx).can_capture())
            || self
                .docks
                .panes
                .values()
                .any(|p| p.view.entity_id() == id && p.view.read(cx).capture_title(cx).is_some())
    }

    pub(super) fn capture_view(&mut self, id: EntityId, cx: &mut Context<Self>) {
        // The view can close while the menu lists it.
        if !self.can_capture(id, cx) {
            return;
        }
        if self.tools_button.busy {
            return self.finish_screenshot(Err(anyhow::Error::msg(BUSY)), cx);
        }
        let place = usual_place(cx);
        let page = self.pages.iter().find(|(_, page)| page.entity_id() == id);
        let job = if let Some((_, page)) = page {
            page.update(cx, |page, cx| page.capture(place, true, cx))
        } else {
            let view = self.docks.panes.values().find(|p| p.view.entity_id() == id);
            view.unwrap()
                .view
                .clone()
                .update(cx, |view, cx| view.capture(place, cx))
        };
        self.tools_button.busy = true;
        self.show_progress("Saving screenshot…", cx);
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |tabs, cx| {
                tabs.tools_button.busy = false;
                tabs.finish_screenshot(result, cx);
            });
        })
        .detach();
    }

    /// Ask the desktop once. Canceling its dialog leaves no trace.
    fn ask_desktop<T: Send + 'static>(
        &mut self,
        job: impl Future<Output = anyhow::Result<Option<T>>> + Send + 'static,
        finish: fn(&mut Self, anyhow::Result<T>, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        if self.tools_button.busy {
            return finish(self, Err(anyhow::Error::msg(BUSY)), cx);
        }
        self.tools_button.busy = true;
        self.clear_notice(cx);
        let job = cx.background_spawn(job);
        cx.spawn(async move |this, cx| {
            let result = job.await.transpose();
            let _ = this.update(cx, |tabs, cx| {
                tabs.tools_button.busy = false;
                match result {
                    Some(result) => finish(tabs, result, cx),
                    None => tabs.clear_notice(cx),
                }
            });
        })
        .detach();
    }

    pub(super) fn screenshot_area(&mut self, cx: &mut Context<Self>) {
        let place = usual_place(cx);
        let job = async move { portal::screenshot(&place).await };
        self.ask_desktop(job, Self::finish_screenshot, cx);
    }

    pub(super) fn pick_color(&mut self, cx: &mut Context<Self>) {
        self.ask_desktop(portal::pick_color(), Self::finish_color, cx);
    }

    fn tools_menu(&mut self) -> Option<&mut Menu> {
        match self.view_menu.as_mut().map(|menu| &mut menu.content) {
            Some(Content::Tools(menu)) => Some(menu),
            Some(_) => None,
            None => self.launcher.tools.menu.as_mut(),
        }
    }

    pub(super) fn open_tools(&mut self, keyboard: bool, w: &mut Window, cx: &mut Context<Self>) {
        let mut menu = Menu::new(self.tools_rows(w, cx));
        if keyboard {
            menu.move_to(0, 0);
        }
        self.show_content(Content::Tools(menu), w, cx);
    }

    pub(super) fn dismiss_tools(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.tools_button.dismissed = self.tools_button.bounds.get().contains(&w.mouse_position());
        self.dismiss_menu(w, cx);
    }

    fn hover_button(&mut self, over: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.view_menu.is_some() || self.tools_button.dismissed {
            self.tools_button.dismissed &= over;
            return;
        }
        if over && self.launcher.tools.menu.is_none() {
            // Take the place of the neighboring button's popup.
            self.launcher = Launcher::default();
            cx.notify();
        }
        self.launcher.tools.over_button = over;
        self.update_hover(w, cx);
    }

    fn update_hover(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let hover = &mut self.launcher.tools;
        hover.transition = None;
        let over = hover.over_button || hover.menu.as_ref().is_some_and(|m| m.over.is_some());
        if over == hover.menu.is_some() {
            return;
        }
        let mut last = w.mouse_position();
        hover.transition = Some(cx.spawn_in(w, async move |this, cx| {
            loop {
                async_io::Timer::after(Duration::from_millis(if over { 180 } else { 200 })).await;
                let wait = this.update_in(cx, |tabs, w, cx| {
                    let now = w.mouse_position();
                    if let Some(menu) = &tabs.launcher.tools.menu
                        && (0..menu.open.len()).any(|level| menu.heading_deeper(level, last, now))
                    {
                        last = now;
                        return true;
                    }
                    let show = over
                        && w.is_window_hovered()
                        && tabs.panel.is_none()
                        && tabs.view_menu.is_none()
                        && tabs.drag.is_none()
                        && !cx.has_active_drag();
                    tabs.launcher.tools.menu = show.then(|| Menu::new(tabs.tools_rows(w, cx)));
                    cx.notify();
                    false
                });
                if !matches!(wait, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn hover_row(&mut self, level: usize, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.tools_menu() else {
            return;
        };
        menu.pending = None;
        // A row can report a pointer that left before its menu closed.
        if level > menu.open.len() || i >= menu.rows(level).len() {
            return;
        }
        menu.move_to(level, i);
        let same = menu.open.get(level) == Some(&i) && menu.open.len() == level + 1;
        if menu.open.len() == level {
            menu.open_at(level, i);
        } else if !same {
            let mut last = w.mouse_position();
            menu.pending = Some(cx.spawn_in(w, async move |this, cx| {
                loop {
                    async_io::Timer::after(Duration::from_millis(200)).await;
                    let wait = this.update_in(cx, |tabs, w, cx| {
                        let now = w.mouse_position();
                        let Some(menu) = tabs.tools_menu() else {
                            return false;
                        };
                        if menu.heading_deeper(level, last, now) {
                            last = now;
                            return true;
                        }
                        if menu.open.len() >= level && i < menu.rows(level).len() {
                            menu.open_at(level, i);
                            cx.notify();
                        }
                        false
                    });
                    if !matches!(wait, Ok(true)) {
                        break;
                    }
                }
            }));
        }
        cx.notify();
    }

    fn choose_tool(&mut self, level: usize, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.tools_menu() else {
            return;
        };
        match menu.rows(level).get(i).map(|row| &row.kind) {
            Some(RowKind::Command(action)) => {
                let action = action.clone();
                self.run_tool(action, false, w, cx);
            }
            Some(RowKind::Submenu(_)) => {
                menu.pending = None;
                menu.move_to(level, i);
                menu.open_at(level, i);
                cx.notify();
            }
            None => {}
        }
    }

    fn run_tool(&mut self, action: Action, keyboard: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.view_menu.is_some() {
            self.menu_action(crate::Handoff::Tab(action), keyboard, w, cx);
        } else {
            self.choose_action(action, w, cx);
        }
    }

    pub(super) fn tools_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let shortcut = self.keys.lookup(&e.keystroke);
        if shortcut == Some(Cmd::Tools) && !e.is_held {
            return self.dismiss_menu(w, cx);
        }
        // Shortcuts shown in the menu work while it is open.
        if !e.is_held
            && let Some(cmd) = shortcut
            && matches!(
                cmd,
                Cmd::ScreenshotArea | Cmd::ScreenshotAll | Cmd::ScreenshotScroll | Cmd::PickColor
            )
        {
            return self.run_tool(Action::Run(cmd), true, w, cx);
        }
        let Some(menu) = self.tools_menu() else {
            return;
        };
        match menu.key(e) {
            Key::Run(action) => self.run_tool(action, true, w, cx),
            Key::Close => self.dismiss_menu(w, cx),
            Key::Stay => cx.notify(),
        }
    }

    pub(super) fn tools_button(&self, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let theme = Theme::get(cx);
        let stop = self.scroll_shot_active();
        let label = tr(if stop {
            "Stop scroll select"
        } else {
            Cmd::Tools.spec().title
        });
        let open = self.launcher.tools.menu.is_some()
            || matches!(&self.view_menu, Some(menu) if matches!(menu.content, Content::Tools(_)));
        let bounds = self.tools_button.bounds.clone();
        crate::button::button("tools", label)
            .relative()
            .flex_none()
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .hover(|s| s.bg(rgb(theme.toolbar.mix(theme.accent, 17).0)))
            .active(|s| s.bg(rgb(theme.toolbar.mix(theme.accent, 28).0)))
            .on_any_mouse_down(|_, w, _| w.prevent_default())
            .child(
                gpui::canvas(move |area, _, _| bounds.set(area), |_, _, _, _| ())
                    .absolute()
                    .size_full(),
            )
            .map(|s| {
                if stop {
                    return s
                        .tooltip(super::tip(label))
                        .child(crate::icon!("square", 20.).text_color(rgb(theme.ui().error)))
                        .on_click(cx.listener(|tabs, _, _, cx| {
                            tabs.tools_button.dismissed = true;
                            tabs.stop_scroll_shot(cx);
                        }));
                }
                s.when(w.is_a11y_active(), |s| {
                    let shortcut = self.keys.label(Cmd::Tools);
                    s.aria_expanded(open)
                        .when(!shortcut.is_empty(), |s| s.aria_keyshortcuts(shortcut))
                })
                .when(open, |s| s.bg(rgb(theme.toolbar.mix(theme.accent, 17).0)))
                .child(crate::icon!("wrench", 20.).text_color(rgb(theme.toolbar.ink(0xc5d5e9))))
                .on_hover(cx.listener(|tabs, over, w, cx| tabs.hover_button(*over, w, cx)))
                .on_click(cx.listener(|tabs, _, w, cx| tabs.open_tools(false, w, cx)))
            })
    }

    pub(super) fn render_tools(&self, menu: &Menu, cx: &Context<Self>) -> Div {
        let button = self.tools_button.bounds.get();
        let width = |level| ui_width(cx, [360., 310., 340.][level]);
        let panel = |level| Panel {
            panel: self.tools_panel(menu, level, cx),
            width: width(level),
            scroll: menu.scroll[level].clone(),
        };
        let mut layers = div().absolute().child(
            deferred(
                anchored()
                    .position(point(button.left() - px(12.), button.bottom()))
                    .snap_to_window_with_margin(MENU_MARGIN)
                    .child(panel(0)),
            )
            .priority(4),
        );
        for (level, &row) in menu.open.iter().enumerate() {
            layers = layers.child(
                deferred(Flyout {
                    panel: panel(level + 1),
                    parent: menu.scroll[level].clone(),
                    row,
                })
                .priority(5 + level),
            );
        }
        layers
    }

    fn tools_panel(&self, menu: &Menu, level: usize, cx: &Context<Self>) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let rows = menu.rows(level);
        let nested = rows.iter().any(|row| row.children().is_some());
        let mut panel = popup(cx)
            .id(("tools-menu", level))
            .role(Role::Menu)
            .aria_label(tr(Cmd::Tools.spec().title))
            .occlude()
            .on_hover(cx.listener(move |tabs, over: &bool, w, cx| {
                if let Some(menu) = tabs.tools_menu() {
                    if *over {
                        menu.over = Some(level);
                    } else if menu.over == Some(level) {
                        menu.over = None;
                    }
                }
                if tabs.view_menu.is_none() {
                    tabs.update_hover(w, cx);
                }
            }))
            .when(level == 0 && self.view_menu.is_none(), |s| {
                s.on_mouse_down_out(cx.listener(|tabs, e: &MouseDownEvent, _, cx| {
                    // Submenus lie outside this panel but belong to it.
                    if tabs.tools_menu().is_some_and(|m| !m.contains(e.position)) {
                        tabs.launcher = Launcher::default();
                        cx.notify();
                    }
                }))
            });
        for (i, row) in rows.iter().enumerate() {
            let open = menu.open.get(level) == Some(&i);
            let mark = row.view.and_then(|id| self.view_mark(id, cx));
            let item = menu_row(
                row.label.clone(),
                row.shortcut.clone().into(),
                open || menu.cursor[level] == Some(i),
                true,
                false,
                mark,
                cx,
            )
            .id(("tool", i))
            .role(Role::MenuItem)
            .aria_label(row.label.clone())
            .when_some(row.note, |s, note| {
                s.child(
                    div()
                        .flex_none()
                        .text_size(crate::theme::ui_text(cx) * 0.85)
                        .text_color(rgb(ui.muted))
                        .child(tr(note)),
                )
            })
            .when(row.children().is_some(), |s| {
                s.aria_expanded(open)
                    .child(crate::icon!("chevron-right", 14.).ml_2())
            })
            // Keep the shortcuts of all rows in one column.
            .when(nested && row.children().is_none(), |s| {
                s.child(div().flex_none().w(px(14.)).ml_2())
            })
            .on_hover(cx.listener(move |tabs, over: &bool, w, cx| {
                if *over {
                    tabs.hover_row(level, i, w, cx);
                }
            }))
            .on_click(cx.listener(move |tabs, _, w, cx| tabs.choose_tool(level, i, w, cx)));
            // A divider belongs to the next row, so indexes count only rows.
            panel = panel.child(
                div()
                    .flex_none()
                    .when(row.divider, |s| {
                        s.child(div().h(px(1.)).my(px(4.)).mx_2().bg(rgb(ui.border)))
                    })
                    .child(item),
            );
        }
        panel
    }

    fn view_mark(&self, id: EntityId, cx: &App) -> Option<Div> {
        if let Some((key, _)) = self.pages.iter().find(|(_, page)| page.entity_id() == id) {
            return Some(self.view_header(*key, cx).mark().icon());
        }
        let mut panes = self.docks.panes.iter();
        let (item, _) = panes.find(|(_, p)| p.view.entity_id() == id)?;
        Some(item.icon(18.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Keystroke, size};

    fn row(name: &'static str, rows: Vec<Row>) -> Row {
        let kind = if rows.is_empty() {
            RowKind::Command(Action::Open)
        } else {
            RowKind::Submenu(rows)
        };
        Row::new(name, String::new(), kind)
    }

    fn press(menu: &mut Menu, keys: &'static str) -> Vec<bool> {
        keys.split(' ')
            .map(|key| {
                matches!(
                    menu.key(&KeyDownEvent {
                        keystroke: Keystroke::parse(key).unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    }),
                    Key::Run(_) | Key::Close
                )
            })
            .collect()
    }

    #[test]
    fn keys_open_both_submenus_and_return_one_level_at_a_time() {
        let views = vec![row("one", vec![]), row("two", vec![])];
        let shots = vec![row("area", vec![]), row("all", views)];
        let mut menu = Menu::new(vec![row("shot", shots), row("color", vec![])]);
        press(&mut menu, "down right down enter up");
        assert_eq!((menu.level, &menu.open[..]), (2, &[0, 1][..]));
        assert_eq!(menu.cursor, [Some(0), Some(1), Some(1)]);
        assert_eq!(press(&mut menu, "enter"), [true]);
        press(&mut menu, "left");
        assert_eq!((menu.level, &menu.open[..]), (1, &[0][..]));
        assert_eq!(
            press(&mut menu, "escape right escape escape")[2..],
            [false, true]
        );
    }

    #[test]
    fn moving_past_an_open_submenu_closes_only_deeper_levels() {
        let views = vec![row("one", vec![])];
        let shots = vec![row("all", views), row("scroll", vec![])];
        let mut menu = Menu::new(vec![row("shot", shots)]);
        press(&mut menu, "down right right left down");
        assert_eq!((menu.level, &menu.open[..]), (1, &[0][..]));
        assert_eq!(menu.cursor, [Some(0), Some(1), None]);
    }

    #[test]
    fn a_diagonal_move_heads_to_a_submenu_on_either_side() {
        let menu = Bounds::new(point(px(300.), px(100.)), size(px(200.), px(100.)));
        let heading = |from: (f32, f32), to: (f32, f32)| {
            heading_to(
                menu,
                point(px(from.0), px(from.1)),
                point(px(to.0), px(to.1)),
            )
        };
        assert!(heading((200., 110.), (230., 130.)));
        assert!(heading((600., 110.), (560., 125.)));
        assert!(!heading((200., 110.), (201., 140.)), "straight down");
        assert!(!heading((200., 110.), (170., 110.)), "away");
        assert!(!heading((200., 110.), (200., 110.)), "resting");
        assert!(!heading((400., 90.), (400., 95.)), "menu below its row");
    }
}
