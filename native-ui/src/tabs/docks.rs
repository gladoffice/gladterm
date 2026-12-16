//! Docks belong to a window. A view has one owner even if the user moves
//! it between edges.
mod follow;

use super::{
    Panel, Tabs,
    layout::{Axis, Rect, STRIP},
    tip,
};
use crate::{
    dock_plugin::{self, PluginView},
    i18n::tr,
    views::{Cd, Kind, ReturnFocus, Views},
};
use gpui::{Context, Div, Entity, MouseButton, Window, div, prelude::*, px, rgb};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Side {
    Left,
    Right,
    Bottom,
}
pub const EDGES: [Side; 3] = [Side::Left, Side::Right, Side::Bottom];

enum Change {
    Hide(Side),
    Select(Side, usize),
    Move(Side, Side),
    Close(Side, usize),
    Preview(Kind),
}

impl Side {
    pub fn axis(self) -> Axis {
        if self == Side::Bottom {
            Axis::Down
        } else {
            Axis::Across
        }
    }
    pub(super) fn default_size(self, active: Option<&Item>) -> f32 {
        match (self, active) {
            (Self::Left, Some(Item::Sessions)) => 380.,
            (Self::Left, Some(Item::Inbox)) => 304.,
            (Self::Right, _) => 360.,
            (Self::Left, _) => 252.,
            (Self::Bottom, _) => 260.,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Item {
    Sessions,
    Inbox,
    Builtin(Kind),
    Plugin(String),
}
impl Item {
    fn title(&self) -> &str {
        match self {
            Self::Builtin(Kind::Files) => tr("Files"),
            Self::Builtin(Kind::Text) => tr("Code"),
            Self::Builtin(Kind::Hex) => tr("Hex"),
            Self::Builtin(Kind::History) => tr("History"),
            Self::Builtin(Kind::Diff) => tr("Diff"),
            Self::Sessions => tr("Sessions"),
            Self::Inbox => tr("Inbox"),
            Self::Plugin(name) => name,
        }
    }
    fn edge(&self) -> Side {
        match self {
            Self::Inbox | Self::Sessions | Self::Builtin(Kind::Files | Kind::History) => Side::Left,
            _ => Side::Right,
        }
    }
}
pub(super) struct Dock {
    pub size: f32,
    pub visible: bool,
    items: Vec<Item>,
    selected: usize,
    scroll: gpui::ScrollHandle,
}
impl Dock {
    fn new(size: f32) -> Self {
        Self {
            size,
            visible: false,
            items: vec![],
            selected: 0,
            scroll: Default::default(),
        }
    }
    pub fn active(&self) -> Option<&Item> {
        if self.visible {
            self.items.get(self.selected)
        } else {
            None
        }
    }
    fn remove(&mut self, item: &Item) {
        if let Some(i) = self.items.iter().position(|v| v == item) {
            self.items.remove(i);
            if i < self.selected || self.selected == self.items.len() {
                self.selected = self.selected.saturating_sub(1);
            }
            if self.items.is_empty() {
                self.visible = false;
            } else {
                self.scroll.scroll_to_item(self.selected);
            }
        }
    }
    pub(super) fn select(&mut self, item: Item) {
        self.selected = self
            .items
            .iter()
            .position(|v| *v == item)
            .unwrap_or_else(|| {
                self.items.push(item);
                self.items.len() - 1
            });
        self.scroll.scroll_to_item(self.selected);
        self.visible = true;
    }
}
pub(super) struct Docks {
    pub project: PathBuf,
    pub slots: [Dock; 3],
    views: Option<Entity<Views>>,
    files_focus: gpui::FocusHandle,
    following: Option<follow::Subscription>,
    plugins: HashMap<String, Entity<PluginView>>,
}

impl Docks {
    pub fn new(project: PathBuf, files_focus: gpui::FocusHandle) -> Self {
        Self {
            project,
            slots: EDGES.map(|side| Dock::new(side.default_size(None))),
            views: None,
            files_focus,
            following: None,
            plugins: HashMap::new(),
        }
    }
    pub fn edge(&self, item: &Item) -> Option<Side> {
        EDGES
            .into_iter()
            .find(|&side| self.slots[side as usize].items.contains(item))
    }
    pub fn display(&mut self, item: Item) -> Side {
        let side = self.edge(&item).unwrap_or_else(|| {
            let side = item.edge();
            if matches!(item, Item::Sessions | Item::Inbox) {
                let slot = &mut self.slots[side as usize];
                slot.size = slot.size.max(side.default_size(Some(&item)));
            }
            side
        });
        self.slots[side as usize].select(item);
        side
    }
}

pub(super) struct Menu {
    plugins: Vec<(String, PathBuf)>,
    error: Option<String>,
}
const ENTRIES: [(&str, &str, &str); 6] = [
    ("n", "Focus next pane", "Ctrl Shift Space"),
    ("f", "Files", "Project tree"),
    ("t", "Code editor", "Syntax highlighting"),
    ("x", "Hex editor", "Bytes and ASCII"),
    ("h", "Git history", "Project or file"),
    ("d", "Git diff", "Changes or commit"),
];
impl Menu {
    pub fn render(&self, card: Div, cx: &mut Context<Tabs>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let mut rows = div().id("layout-choices").min_h_0().overflow_y_scroll();
        let row = |key: String, title: String, hint: &'static str, i: usize| {
            div()
                .id(("layout", i))
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(36.))
                .rounded_md()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(ui.hover)))
                .child(
                    div()
                        .flex_none()
                        .min_w(px(23.))
                        .h(px(23.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(ui.border))
                        .bg(rgb(ui.control))
                        .text_size(crate::theme::ui_text(cx, 12.))
                        .text_color(rgb(ui.link))
                        .child(key.to_uppercase()),
                )
                .child(div().flex_1().min_w_0().truncate().child(title))
                .child(
                    div()
                        .text_size(crate::theme::ui_text(cx, 13.))
                        .text_color(rgb(ui.muted))
                        .child(tr(hint)),
                )
                .on_click(cx.listener(move |tabs, _, w, cx| tabs.menu_choice(i, w, cx)))
        };
        for (i, (key, title, hint)) in ENTRIES.into_iter().enumerate() {
            rows = rows.child(row(key.into(), tr(title).into(), hint, i));
        }
        for (i, (title, _)) in self.plugins.iter().enumerate() {
            rows = rows.child(row(
                (i + 1).to_string(),
                title.clone(),
                "Lua view",
                ENTRIES.len() + i,
            ));
        }
        if let Some(e) = &self.error {
            rows = rows.child(div().text_color(rgb(ui.error)).child(e.clone()));
        }
        card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(px(20.)).child(tr("Layout & views")))
                .child(Tabs::panel_close(cx)),
        )
        .child(rows)
        .child(
            div()
                .text_size(px(13.))
                .text_color(rgb(ui.muted))
                .child(tr("Ctrl Shift    B   Left      K   Right      J   Bottom")),
        )
    }
}
impl Tabs {
    pub(super) fn display_sessions(&mut self) {
        self.docks.display(Item::Sessions);
    }

    pub(super) fn sessions_visible(&self) -> bool {
        self.docks
            .slots
            .iter()
            .any(|slot| slot.active() == Some(&Item::Sessions))
    }

    pub(super) fn conceal_sessions(&mut self) {
        if let Some(slot) = self
            .docks
            .slots
            .iter_mut()
            .find(|s| s.active() == Some(&Item::Sessions))
        {
            slot.visible = false;
        }
    }

    pub(super) fn layout_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (plugins, error) = match dock_plugin::discover() {
            Ok(v) => (v, None),
            Err(e) => (vec![], Some(format!("{e:#}"))),
        };
        self.present(Panel::Layout(Menu { plugins, error }), w, cx);
    }
    pub(super) fn menu_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = ENTRIES.iter().position(|e| e.0 == key).or_else(|| {
            key.parse::<usize>()
                .ok()
                .filter(|n| *n > 0 && *n < 10)
                .map(|n| ENTRIES.len() + n - 1)
        }) {
            self.menu_choice(i, w, cx);
        }
    }
    fn menu_choice(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Layout(menu)) = &self.panel else {
            return;
        };
        let item = match ENTRIES.get(index).map(|e| e.0) {
            Some("n") => return self.cycle(false, w, cx),
            Some("f") => Item::Builtin(Kind::Files),
            Some("t") => Item::Builtin(Kind::Text),
            Some("x") => Item::Builtin(Kind::Hex),
            Some("h") => Item::Builtin(Kind::History),
            Some("d") => Item::Builtin(Kind::Diff),
            _ => {
                let Some((name, path)) = menu.plugins.get(index - ENTRIES.len()) else {
                    return;
                };
                self.docks.plugins.entry(name.clone()).or_insert_with(|| {
                    cx.new(|cx| PluginView::new(path.clone(), self.docks.project.clone(), cx))
                });
                Item::Plugin(name.clone())
            }
        };
        let side = self.docks.display(item);
        self.show_dock(side, w, cx);
    }
    pub(super) fn toggle(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let slot = &mut self.docks.slots[side as usize];
        if slot.items.is_empty() {
            let item = Item::Builtin(match side {
                Side::Left => Kind::Files,
                Side::Right => Kind::Text,
                Side::Bottom => Kind::Diff,
            });
            self.move_view(item, side);
        } else {
            slot.visible = !slot.visible;
        }
        self.show_dock(side, w, cx);
    }
    fn move_view(&mut self, item: Item, to: Side) {
        if let Some(from) = self.docks.edge(&item) {
            self.docks.slots[from as usize].remove(&item);
        }
        self.docks.slots[to as usize].select(item);
    }
    fn change_dock(&mut self, change: Change, w: &mut Window, cx: &mut Context<Self>) {
        // Keep the dock tabs in place until the pending click is confirmed or canceled.
        if self
            .pages
            .get(self.current)
            .is_some_and(|(_, page)| page.read(cx).handoff.is_some())
        {
            return;
        }
        let side = match change {
            Change::Hide(side) => {
                self.docks.slots[side as usize].visible = false;
                side
            }
            Change::Select(side, i) => {
                let dock = &mut self.docks.slots[side as usize];
                dock.selected = i;
                dock.scroll.scroll_to_item(i);
                side
            }
            Change::Move(from, to) => {
                let view = self.docks.slots[from as usize].active().unwrap().clone();
                self.move_view(view, to);
                to
            }
            Change::Preview(kind) => self.docks.display(Item::Builtin(kind)),
            Change::Close(side, i) => {
                let dock = &mut self.docks.slots[side as usize];
                let view = dock.items[i].clone();
                if let Item::Plugin(name) = &view {
                    self.docks.plugins.remove(name);
                }
                dock.remove(&view);
                side
            }
        };
        self.show_dock(side, w, cx);
    }
    pub(super) fn visible_views(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sync_board(cx);
        let visible: Vec<_> = self
            .docks
            .slots
            .iter()
            .filter_map(|s| match s.active() {
                Some(Item::Builtin(k)) => Some(*k),
                _ => None,
            })
            .collect();
        if self.docks.views.is_none() && !visible.is_empty() {
            let views = cx.new(|cx| Views::new(self.docks.project.clone(), cx));
            cx.observe(&views, |tabs, views, cx| {
                tabs.sync_follow(&views, cx);
                cx.notify();
            })
            .detach();
            cx.subscribe_in(&views, w, |tabs, _, _: &ReturnFocus, w, cx| {
                tabs.show(w, cx)
            })
            .detach();
            cx.subscribe_in(&views, w, |tabs, _, cd: &Cd, w, cx| {
                tabs.preview_cd(&cd.0, w, cx)
            })
            .detach();
            cx.subscribe_in(&views, w, |tabs, _, kind: &Kind, w, cx| {
                if tabs.panel.is_some() {
                    return;
                }
                tabs.change_dock(Change::Preview(*kind), w, cx);
            })
            .detach();
            self.docks.views = Some(views);
        }
        if let Some(views) = &self.docks.views {
            views.update(cx, |v, cx| {
                v.terminals = self
                    .pages
                    .iter()
                    .filter_map(|(key, page)| {
                        let page = page.read(cx);
                        (self.launchers.is_some() && page.route.host().is_none())
                            .then_some((*key, page.view.id))
                    })
                    .collect();
                v.set_visible(&visible, cx);
            });
        }
    }

    pub(super) fn render_dock(
        &self,
        side: Side,
        rect: Rect,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let dock = &self.docks.slots[side as usize];
        let item = dock.active().unwrap();
        let ui = crate::theme::Theme::get(cx).ui();
        let mut tabs = div()
            .id(("dock-tabs", side as usize))
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&dock.scroll)
            .text_size(crate::theme::ui_text(cx, 13.));
        for (i, v) in dock.items.iter().enumerate() {
            let title = gpui::SharedString::from(v.title().to_owned());
            tabs = tabs.child(
                div()
                    .id(("view", i))
                    .px_2()
                    .flex_none()
                    .h(px(STRIP))
                    .flex()
                    .items_center()
                    .max_w(px(130.))
                    .text_color(rgb(ui.muted))
                    .cursor_pointer()
                    .tooltip(tip(title.clone()))
                    .child(div().min_w_0().truncate().child(title))
                    .when(v == item, |s| {
                        s.bg(rgb(ui.selected))
                            .border_b_2()
                            .border_color(rgb(ui.accent))
                            .text_color(rgb(ui.text))
                    })
                    .hover(move |s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |tabs, _, w, cx| {
                            w.prevent_default();
                            tabs.change_dock(Change::Close(side, i), w, cx)
                        }),
                    )
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.change_dock(Change::Select(side, i), w, cx);
                    })),
            );
        }
        let button = |icon: gpui::Div, label: &'static str| {
            div()
                .id(label)
                .role(gpui::Role::Button)
                .aria_label(tr(label))
                .flex_none()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .rounded_md()
                .tooltip(tip(tr(label)))
                .child(icon)
                .hover(move |s| {
                    if label == "Close view" {
                        s.bg(rgb(0x803945)).text_color(rgb(0xffffff))
                    } else {
                        s.bg(rgb(ui.hover))
                    }
                })
        };
        let mut header = div()
            .h(px(STRIP))
            .flex_none()
            .px_1()
            .flex()
            .items_center()
            .bg(rgb(ui.panel))
            .child(tabs);
        for to in EDGES.into_iter().filter(|&s| s != side) {
            let (icon, label) = match to {
                Side::Left => (crate::icon!("panel-left", 15.), "Move view to left dock"),
                Side::Right => (crate::icon!("panel-right", 15.), "Move view to right dock"),
                Side::Bottom => (
                    crate::icon!("panel-bottom", 15.),
                    "Move view to bottom dock",
                ),
            };
            header = header.child(button(icon, label).on_click(
                cx.listener(move |t, _, w, cx| t.change_dock(Change::Move(side, to), w, cx)),
            ));
        }
        header = header
            .child(button(crate::icon!("minus", 16.), "Hide dock").on_click(
                cx.listener(move |t, _, w, cx| t.change_dock(Change::Hide(side), w, cx)),
            ));
        let selected = dock.selected;
        header = header.child(button(crate::icon!("x", 16.), "Close view").on_click(
            cx.listener(move |t, _, w, cx| t.change_dock(Change::Close(side, selected), w, cx)),
        ));
        let root = rect
            .element()
            .id(("dock", side as usize))
            .flex()
            .flex_col()
            .bg(rgb(ui.field))
            .text_color(rgb(ui.text))
            .text_size(px(14.))
            .line_height(px(22.))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(header);
        let body = div().flex_1().min_h_0().min_w_0().overflow_hidden();
        let body = match item {
            Item::Inbox => body.child(self.render_inbox(cx)),
            Item::Sessions => body.child(self.render_sessions(cx)),
            Item::Plugin(name) => body.child(self.docks.plugins[name].clone()),
            Item::Builtin(kind) => body.child(
                self.docks
                    .views
                    .as_ref()
                    .unwrap()
                    .update(cx, |v, cx| v.render_view(*kind, cx)),
            ),
        };
        root.when(matches!(item, Item::Builtin(Kind::Files)), |root| {
            root.track_focus(&self.docks.files_focus)
                .capture_any_mouse_down(cx.listener(|tabs, _, w, cx| {
                    w.focus(&tabs.docks.files_focus, cx);
                }))
        })
        .child(body)
    }

    pub(super) fn show_dock(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        self.show(w, cx);
        match self.docks.slots[side as usize].active() {
            Some(Item::Sessions) => self.focus_sessions(w, cx),
            Some(Item::Builtin(Kind::Files)) => w.focus(&self.docks.files_focus, cx),
            Some(Item::Builtin(kind)) => {
                if let Some(focus) = self
                    .docks
                    .views
                    .as_ref()
                    .and_then(|v| v.read(cx).editor_focus(*kind, cx))
                {
                    w.focus(&focus, cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn guard_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(kind) = self
            .docks
            .views
            .as_ref()
            .and_then(|v| v.update(cx, |v, cx| v.guard_edit(cx)))
        else {
            return false;
        };
        let side = self.docks.display(Item::Builtin(kind));
        self.show_dock(side, w, cx);
        true
    }
}
