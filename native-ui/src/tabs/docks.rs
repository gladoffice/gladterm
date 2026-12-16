//! Docks belong to a window. A view has one owner even if the user moves
//! it between edges. A hidden Yazi is still an ordinary, attached PTY.
use super::{
    Action, Group, Mode, Panel, Placement, Tabs,
    layout::{Axis, Rect, STRIP},
    tip,
};
use crate::{
    dock_plugin::{self, PluginView},
    i18n::tr,
    views::{Kind, Views},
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

#[derive(Clone, Copy)]
pub enum Change {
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
            (Self::Left, Some(Item::Board)) => 304.,
            (Self::Left, Some(Item::Yazi)) | (Self::Right, _) => 360.,
            (Self::Left, _) => 252.,
            (Self::Bottom, _) => 260.,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Item {
    Board,
    Builtin(Kind),
    Yazi,
    Plugin(String),
}
impl Item {
    fn title(&self) -> &str {
        match self {
            Self::Builtin(Kind::Files) => tr("Files"),
            Self::Builtin(Kind::Text) => tr("Text"),
            Self::Builtin(Kind::Hex) => tr("Hex"),
            Self::Builtin(Kind::History) => tr("History"),
            Self::Builtin(Kind::Diff) => tr("Diff"),
            Self::Board => tr("Workspaces"),
            Self::Yazi => "Yazi",
            Self::Plugin(name) => name,
        }
    }
    fn edge(&self) -> Side {
        match self {
            Self::Board | Self::Builtin(Kind::Files | Kind::History) | Self::Yazi => Side::Left,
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
    pub yazi: Option<u64>,
    views: Option<Entity<Views>>,
    plugins: HashMap<String, Entity<PluginView>>,
}

impl Docks {
    pub fn new(project: PathBuf) -> Self {
        Self {
            project,
            slots: EDGES.map(|side| Dock::new(side.default_size(None))),
            yazi: None,
            views: None,
            plugins: HashMap::new(),
        }
    }
    pub fn edge(&self, item: &Item) -> Option<Side> {
        EDGES
            .into_iter()
            .find(|&side| self.slots[side as usize].items.contains(item))
    }
    fn destination(&self, item: &Item) -> Side {
        self.edge(item).unwrap_or_else(|| item.edge())
    }
    pub fn display(&mut self, item: Item) {
        let side = self.destination(&item);
        self.slots[side as usize].select(item)
    }
    pub fn add_yazi(&mut self, id: u64, side: Side) {
        let slot = &mut self.slots[side as usize];
        if side == Side::Left && slot.items.is_empty() {
            slot.size = slot.size.max(side.default_size(Some(&Item::Yazi)));
        }
        self.yazi = Some(id);
        slot.select(Item::Yazi);
    }
    pub fn remove_yazi(&mut self) {
        self.yazi = None;
        for slot in &mut self.slots {
            slot.remove(&Item::Yazi);
        }
    }
}

pub(super) struct Menu {
    plugins: Vec<(String, PathBuf)>,
    error: Option<String>,
}
const ENTRIES: [(&str, &str, &str); 9] = [
    ("r", "Split right", "Ctrl Shift →"),
    ("b", "Split below", "Ctrl Shift ↓"),
    ("n", "Focus next pane", "Ctrl Shift Space"),
    ("y", "Yazi", "Session host"),
    ("f", "Files", "Project tree"),
    ("t", "Text preview", "Syntax highlighting"),
    ("x", "Hex preview", "Bytes and ASCII"),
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
            Some("r") => {
                return self.launch_at(
                    gladterm_control::Action::NewTab,
                    Some((Axis::Across, false)),
                    w,
                    cx,
                );
            }
            Some("b") => {
                return self.launch_at(
                    gladterm_control::Action::NewTab,
                    Some((Axis::Down, false)),
                    w,
                    cx,
                );
            }
            Some("n") => return self.cycle(false, w, cx),
            Some("y") => return self.open_yazi(w, cx),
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
        self.docks.display(item);
        self.docks_changed(w, cx);
    }
    pub(super) fn open_yazi(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.docks.yazi else {
            return self.connect(None, Placement::Yazi(Side::Left), w, cx);
        };
        let index = self.index(id);
        let page = self.pages[index].1.read(cx);
        if page.view.watching() || page.reader.has_draft(cx) {
            self.current = index;
            return self.show(w, cx);
        }
        let side = self.docks.edge(&Item::Yazi).unwrap();
        let path = page.route.path().to_owned();
        let instance = page.view.instance.clone();
        let id = page.view.id;
        let job = cx.background_spawn(async move {
            crate::wire::SessionList::reap_if_exited(&path, &instance, id).await
        });
        self.present(Panel::Busy, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                match result {
                    Err(e) => {
                        return tabs.finish_pending(Some(Panel::ViewError(e.to_string())), w, cx);
                    }
                    Ok(false) => {
                        tabs.current = index;
                        return tabs.finish_pending(None, w, cx);
                    }
                    Ok(true) => {}
                }
                tabs.pages.remove(index);
                tabs.current = tabs.index(tabs.groups[tabs.group].selected);
                tabs.docks.remove_yazi();
                if matches!(tabs.panel, Some(Panel::Closing)) {
                    tabs.finish_pending(None, w, cx);
                } else {
                    tabs.connect(None, Placement::Yazi(side), w, cx);
                }
            });
        })
        .detach();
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
        self.docks_changed(w, cx)
    }
    fn move_view(&mut self, item: Item, to: Side) {
        if let Some(from) = self.docks.edge(&item) {
            self.docks.slots[from as usize].remove(&item);
        }
        self.docks.slots[to as usize].select(item);
    }
    fn change_dock(&mut self, change: Change, w: &mut Window, cx: &mut Context<Self>) {
        let (id, page) = &self.pages[self.current];
        let page = page.read(cx);
        // Keep the dock tabs in place until the pending click is confirmed or canceled.
        if page.handoff.is_some() {
            return;
        }
        let covered = match change {
            Change::Hide(side) | Change::Move(_, side) => Some(side),
            Change::Select(side, i) => {
                (self.docks.slots[side as usize].selected != i).then_some(side)
            }
            Change::Preview(kind) => Some(self.docks.destination(&Item::Builtin(kind))),
            Change::Close(..) => None,
        };
        if self.docks.yazi == Some(*id)
            && covered
                .is_some_and(|side| self.docks.slots[side as usize].active() == Some(&Item::Yazi))
        {
            if !matches!(page.mode, Mode::Review { .. } | Mode::Sending { .. }) {
                self.choose_action(Action::Dock(change), w, cx);
            }
            return;
        }
        self.apply_dock_change(change, w, cx);
    }
    pub(super) fn apply_dock_change(
        &mut self,
        change: Change,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match change {
            Change::Hide(side) => self.docks.slots[side as usize].visible = false,
            Change::Select(side, i) => {
                let dock = &mut self.docks.slots[side as usize];
                dock.selected = i;
                dock.scroll.scroll_to_item(i);
            }
            Change::Move(from, to) => {
                let view = self.docks.slots[from as usize].active().unwrap().clone();
                self.move_view(view, to);
            }
            Change::Preview(kind) => self.docks.display(Item::Builtin(kind)),
            Change::Close(side, i) => {
                let dock = &mut self.docks.slots[side as usize];
                let view = dock.items[i].clone();
                if view == Item::Yazi {
                    // Closing a dock never kills a terminal or discards a draft.
                    let id = self.docks.yazi.unwrap();
                    self.docks.remove_yazi();
                    self.groups.push(Group::new(id));
                } else {
                    if let Item::Plugin(name) = &view {
                        self.docks.plugins.remove(name);
                    }
                    dock.remove(&view);
                }
            }
        }
        self.docks_changed(w, cx)
    }
    pub(super) fn docks_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.docks.yazi == Some(self.pages[self.current].0)
            && !self
                .docks
                .slots
                .iter()
                .any(|d| d.active() == Some(&Item::Yazi))
        {
            self.current = self.index(self.groups[self.group].selected);
        }
        self.show(w, cx);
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
            cx.observe(&views, |_, _, cx| cx.notify()).detach();
            cx.subscribe_in(&views, w, |tabs, _, kind, w, cx| {
                if tabs.panel.is_some() {
                    return;
                }
                tabs.change_dock(Change::Preview(*kind), w, cx);
            })
            .detach();
            self.docks.views = Some(views);
        }
        if let Some(views) = &self.docks.views {
            views.update(cx, |v, cx| v.set_visible(&visible, cx));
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
        let button = |icon: &'static str, label: &'static str| {
            div()
                .id(icon)
                .flex_none()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(15.))
                .cursor_pointer()
                .rounded_md()
                .tooltip(tip(label))
                .child(icon)
                .hover(move |s| {
                    if icon == "×" {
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
                Side::Left => ("◧", tr("Move view to left dock")),
                Side::Right => ("◨", tr("Move view to right dock")),
                Side::Bottom => ("⬒", tr("Move view to bottom dock")),
            };
            header = header.child(button(icon, label).on_click(
                cx.listener(move |t, _, w, cx| t.change_dock(Change::Move(side, to), w, cx)),
            ));
        }
        header = header
            .child(button("−", tr("Hide dock")).on_click(
                cx.listener(move |t, _, w, cx| t.change_dock(Change::Hide(side), w, cx)),
            ));
        let selected = dock.selected;
        let close = if *item == Item::Yazi {
            tr("Move Yazi to a tab")
        } else {
            tr("Close view")
        };
        header = header.child(button("×", close).on_click(
            cx.listener(move |t, _, w, cx| t.change_dock(Change::Close(side, selected), w, cx)),
        ));
        let mut root = rect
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
        match item {
            Item::Board => root = root.child(body.child(self.render_board(cx))),
            Item::Yazi => {}
            Item::Plugin(name) => root = root.child(body.child(self.docks.plugins[name].clone())),
            Item::Builtin(kind) => {
                root = root.child(
                    body.child(
                        self.docks
                            .views
                            .as_ref()
                            .unwrap()
                            .update(cx, |v, cx| v.render_view(*kind, cx)),
                    ),
                )
            }
        }
        root
    }
}
