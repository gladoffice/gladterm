use super::{
    Action, Client, Close, Mode, Placement, Tabs,
    docks::{Item, Side},
    layout::{Axis, Divider, GAP, Rect, STRIP, Tile},
    tip,
};
use crate::i18n::tr;
use gpui::{
    App, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Window, div, prelude::*, px, rgb,
};

#[derive(Clone, Copy)]
pub(super) enum Drag {
    Split(Divider),
    Dock(Side),
}

#[derive(Default)]
pub(super) struct Geometry {
    panes: Vec<(u64, Rect)>,
    docks: Vec<(Side, Rect)>,
    handles: Vec<(Rect, Drag)>,
}

impl Client {
    pub(crate) fn pane_close(&self, cx: &Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let owner = self.tabs.upgrade()?;
        let tabs = owner.read(cx);
        if !matches!(tabs.groups[tabs.group].tree, Tile::Split { .. }) {
            return None;
        }
        let &(key, _) = tabs
            .pages
            .iter()
            .find(|(_, p)| p.entity_id() == cx.entity_id())?;
        if tabs.docks.yazi == Some(key) {
            return None;
        }
        let ui = crate::theme::Theme::get(cx).ui();
        Some(
            div()
                .id("close-pane")
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(23.))
                .rounded_md()
                .cursor_pointer()
                .text_size(px(17.))
                .tooltip(super::toolbar::tip(crate::i18n::tr("Close pane")))
                .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(move |_, w, cx| {
                    owner.update(cx, |tabs, cx| {
                        tabs.choose_action(Action::Close(Close::Pane(key)), w, cx);
                    });
                })
                .child("×"),
        )
    }

    pub(super) fn blur(&mut self, cx: &mut Context<Self>) {
        if self.active {
            self.report_focus(false, cx);
            self.active = false;
            self.grid.cancel_gesture();
            self.ime_check = None;
            self.menu = None;
            self.handoff = None;
            cx.notify();
        }
    }

    pub(super) fn toolbar_state(
        &self,
        cx: &App,
    ) -> (std::mem::Discriminant<Mode>, Option<bool>, bool, bool, bool) {
        (
            std::mem::discriminant(&self.mode),
            self.event_draft(),
            self.reader.hidden_draft(cx).is_some(),
            self.plugins.is_some(),
            self.view.watching(),
        )
    }
}

impl Tabs {
    pub(super) fn index(&self, id: u64) -> usize {
        self.pages.iter().position(|(sid, _)| *sid == id).unwrap()
    }
    pub(super) fn group_action(&self, i: usize) -> Action {
        Action::Select(self.groups[i].selected)
    }
    pub(super) fn can_zoom(&self) -> bool {
        let group = &self.groups[self.group];
        group.selected == self.pages[self.current].0
            && matches!(group.tree, super::layout::Tile::Split { .. })
    }

    pub(super) fn can_split(&self, axis: Axis, w: &Window) -> bool {
        // A failed split must leave both the painted zoom and hit testing intact.
        let normal;
        let geometry = if self.zoomed.is_some() {
            normal = self.arrange(w, None);
            &normal
        } else {
            &self.geometry
        };
        let selected = self.groups[self.group].selected;
        let (_, area) = geometry.panes.iter().find(|p| p.0 == selected).unwrap();
        area.length(axis) >= 2. * axis.minimum() + GAP
    }
    pub(super) fn start_split(
        &mut self,
        axis: Axis,
        before: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_split(axis, w) {
            self.present(
                super::Panel::ViewError(
                    "Enlarge this pane or hide a dock before splitting it again.".into(),
                ),
                w,
                cx,
            );
            return;
        }
        self.connect(None, Placement::Split(axis, before), w, cx);
    }
    pub(super) fn cycle(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.zoomed.take().is_some() {
            self.geometry = self.arrange(w, None);
        }
        let panes = &self.geometry.panes;
        let here = panes
            .iter()
            .position(|p| p.0 == self.pages[self.current].0)
            .unwrap();
        let step = if reverse { panes.len() - 1 } else { 1 };
        let id = panes[(here + step) % panes.len()].0;
        self.panel = None;
        self.select(self.index(id), w, cx)
    }
    pub(super) fn select(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.current = i;
        let (id, client) = self.pages[i].clone();
        if self.zoomed != Some(id) {
            self.zoomed = None;
        }
        if self.docks.yazi == Some(id) {
            self.docks.display(Item::Yazi);
        } else {
            if let Some(previous) = self.groups.get(self.group)
                && !previous.tree.contains(id)
            {
                self.last_tab = Some(previous.selected);
            }
            self.group = self
                .groups
                .iter()
                .position(|g| g.tree.contains(id))
                .unwrap();
            self.groups[self.group].selected = id;
        }
        self.title(w, cx);
        self.scroll.scroll_to_item(self.group);
        self.visible_views(w, cx);
        self.reflow(w, cx);
        client.update(cx, |page, cx| {
            let activate = !page.active;
            page.active = true;
            if !page.focus.contains_focused(w, cx) {
                if matches!(page.mode, Mode::Reader(_)) {
                    page.reader.focus_input(w, cx);
                } else {
                    w.focus(&page.focus, cx);
                }
            }
            if activate {
                page.activation(w, cx);
            }
            cx.notify();
        });
    }

    pub(super) fn neighbour(&self, cmd: gladterm_control::Action) -> Option<u64> {
        use gladterm_control::Action::*;
        let group = &self.groups[self.group];
        let panes = &self.geometry.panes;
        let from = panes.iter().find(|p| p.0 == group.selected)?.1;
        let (x, y) = (from.x + from.w / 2., from.y + from.h / 2.);
        panes
            .iter()
            .filter(|(k, _)| group.tree.contains(*k))
            .filter_map(|(id, r)| {
                let dx = if cmd == Left {
                    from.x - r.x - r.w
                } else {
                    r.x - from.x - from.w
                };
                let dy = if cmd == Up {
                    from.y - r.y - r.h
                } else {
                    r.y - from.y - from.h
                };
                let (along, across) = if matches!(cmd, Left | Right) {
                    (dx, y - y.clamp(r.y, r.y + r.h))
                } else {
                    (dy, x - x.clamp(r.x, r.x + r.w))
                };
                (along >= 0.).then_some((*id, along + across.abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|p| p.0)
    }

    fn arrange(&self, w: &Window, zoomed: Option<u64>) -> Geometry {
        let mut geo = Geometry::default();
        let mut center = Rect::from_window(w.viewport_size());
        let [left, right, bottom] = &self.docks.slots;
        let bottom_on = bottom.active().is_some();
        let l = if left.active().is_some() {
            left.size
        } else {
            0.
        };
        let r = if right.active().is_some() {
            right.size
        } else {
            0.
        };
        let scale = ((center.w - 200. - 2. * GAP) / (l + r).max(1.)).clamp(0., 1.);
        for (side, len) in [
            (
                Side::Bottom,
                if bottom_on {
                    bottom.size.min((center.h - 140.).max(0.))
                } else {
                    0.
                },
            ),
            (Side::Left, (l * scale).round()),
            (Side::Right, (r * scale).round()),
        ] {
            if len == 0. {
                continue;
            }
            let axis = side.axis();
            let [a, gap, b] = center.cut(
                axis,
                if side == Side::Left {
                    len
                } else {
                    center.length(axis) - GAP - len
                },
            );
            let (dock, rest) = if side == Side::Left { (a, b) } else { (b, a) };
            center = rest;
            geo.docks.push((side, dock));
            geo.handles.push((gap, Drag::Dock(side)));
        }
        let mut bars = vec![];
        if let Some(id) = zoomed {
            geo.panes.push((id, center));
        } else {
            self.groups[self.group]
                .tree
                .arrange(center, &mut geo.panes, &mut bars);
        }
        geo.handles
            .extend(bars.into_iter().map(|b| (b.bar, Drag::Split(b))));
        for (side, rect) in &geo.docks {
            if self.docks.slots[*side as usize].active() == Some(&Item::Yazi) {
                geo.panes.push((
                    self.docks.yazi.unwrap(),
                    Rect {
                        y: rect.y + STRIP,
                        h: rect.h - STRIP,
                        ..*rect
                    },
                ));
            }
        }
        geo
    }
    pub(super) fn suspend(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.drag = None;
        for (_, page) in &self.pages {
            if page.read(cx).area.is_some() {
                page.update(cx, |p, cx| p.hide(w, cx));
            }
        }
    }
    pub(super) fn reflow(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.geometry = self.arrange(w, self.zoomed);
        for (i, (id, client)) in self.pages.iter().enumerate() {
            let area = self.geometry.panes.iter().find(|p| p.0 == *id).map(|p| p.1);
            let page = client.read(cx);
            if page.area == area && !(page.active && i != self.current) {
                continue;
            }
            client.update(cx, |p, cx| {
                let Some(rect) = area else {
                    return p.hide(w, cx);
                };
                if i != self.current {
                    p.blur(cx);
                }
                if p.area.is_none() {
                    p.view.set_pacing(w.is_visible(), w.refresh_interval(cx));
                }
                p.area = Some(rect);
                if matches!(p.mode, Mode::Sleeping) {
                    p.enable(w, cx);
                } else {
                    p.resize(w, cx);
                }
                cx.notify();
            })
        }
        cx.notify();
    }

    fn pointer(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.app_menu.is_some() {
            return;
        }
        let Some((id, rect)) = self
            .geometry
            .panes
            .iter()
            .find(|(_, rect)| rect.contains(e.position))
        else {
            return;
        };
        let source = &self.pages[self.current].1;
        let current = *id == self.pages[self.current].0;
        // A footer button targets its own pane without first focusing it.
        let footer = e.position.y >= px(rect.y + rect.h - crate::FOOTER);
        if current && !footer {
            return;
        }
        if matches!(
            source.read(cx).mode,
            Mode::Review { .. } | Mode::Sending { .. }
        ) {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if footer {
            return;
        }
        if source.read(cx).ime.pointer_switch() != crate::Switch::Immediate
            || source.read(cx).composing(cx)
        {
            w.prevent_default();
            cx.stop_propagation();
            source.update(cx, |p, cx| {
                p.request(crate::Handoff::Tab(Action::Select(*id)), w, cx)
            });
        } else {
            self.select(self.index(*id), w, cx);
        }
    }

    fn drag_move(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.title_drag.motion(e, w);
        let Some(drag) = self.drag else { return };
        if !e.dragging() {
            self.drag = None;
            return;
        }
        let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
        let root = Rect::from_window(w.viewport_size());
        match drag {
            Drag::Dock(side) => {
                let extent = match side {
                    Side::Left => x,
                    Side::Right => root.w - x,
                    Side::Bottom => root.y + root.h - y,
                };
                self.docks.slots[side as usize].size = extent.clamp(
                    if side == Side::Bottom { 112. } else { 170. },
                    (root.length(side.axis()) - 100.).max(170.),
                );
            }
            Drag::Split(d) => {
                let here = if d.axis == Axis::Across {
                    x - d.parent.x
                } else {
                    y - d.parent.y
                };
                self.groups[self.group].tree.drag(
                    d.second,
                    (here - GAP / 2.) / (d.parent.length(d.axis) - GAP).max(1.),
                );
            }
        }
        self.reflow(w, cx);
    }

    fn end_drag(&mut self, _: &gpui::MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.drag = None;
        self.title_drag = Default::default();
    }
}

impl Render for Tabs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.window_theme(cx);
        let root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(theme.background.0))
            .capture_any_mouse_down(cx.listener(|s, _, _, _| s.title_drag = Default::default()))
            .on_mouse_move(cx.listener(Self::drag_move))
            .capture_any_mouse_up(cx.listener(Self::end_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end_drag));
        if let Some(panel) = &self.panel {
            return root
                .child(self.render_panel(panel, cx))
                .child(self.toolbar(window, cx))
                .children(super::toolbar::resize_handles(window));
        }
        let active = &self.pages[self.current].1;
        let toolbar = self.toolbar(window, cx);
        let mut root = root
            .font_family(cx.global::<crate::theme::Preferences>().ui_family.clone())
            .text_size(crate::theme::ui_text(cx, 15.))
            .line_height(px(22.))
            .text_color(rgb(theme.ui().text))
            .capture_key_down(|e, w, cx| {
                if e.keystroke.key == "escape" && cx.stop_active_drag(w) {
                    cx.stop_propagation();
                }
            })
            .capture_any_mouse_down(cx.listener(Self::pointer))
            .child(toolbar);
        for &(side, rect) in &self.geometry.docks {
            root = root.child(self.render_dock(side, rect, cx));
        }
        for &(id, rect) in &self.geometry.panes {
            let client = &self.pages[self.index(id)].1;
            root = root.child(rect.element().id(("pane", id)).child(client.clone()).when(
                self.geometry.panes.len() > 1 && client == active,
                |d| {
                    d.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .border_1()
                            .border_t_2()
                            .border_color(rgb(theme.accent.0)),
                    )
                },
            ));
        }
        for (i, &(rect, drag)) in self.geometry.handles.iter().enumerate() {
            let (axis, hint) = match drag {
                Drag::Dock(s) => (
                    s.axis(),
                    tr("Drag to resize. Double-click to reset the dock."),
                ),
                Drag::Split(d) => (
                    d.axis,
                    tr("Drag to resize. Double-click to balance this split."),
                ),
            };
            root = root.child(
                rect.element()
                    .id(("divider", i))
                    .bg(rgb(theme.tab.mix(theme.background, 30).0))
                    .tooltip(tip(hint))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .rounded_full()
                            .bg(rgb(theme.tab.ink(0x879fb9)))
                            .when(axis == Axis::Across, |s| s.w(px(2.)).h(px(32.)))
                            .when(axis == Axis::Down, |s| s.h(px(2.)).w(px(32.))),
                    )
                    .hover(move |s| s.bg(rgb(theme.accent.0)))
                    .active(move |s| s.bg(rgb(theme.accent.0)))
                    .map(|s| {
                        if axis == Axis::Across {
                            s.cursor_col_resize()
                        } else {
                            s.cursor_row_resize()
                        }
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |t, event: &MouseDownEvent, w, cx| {
                            w.prevent_default();
                            if event.click_count == 2 {
                                match drag {
                                    Drag::Split(divider) => {
                                        t.groups[t.group].tree.drag(divider.second, 0.5);
                                    }
                                    Drag::Dock(side) => {
                                        let dock = &mut t.docks.slots[side as usize];
                                        dock.size = side.default_size(dock.active());
                                    }
                                }
                                t.reflow(w, cx);
                            } else {
                                t.drag = Some(drag);
                            }
                        }),
                    ),
            );
        }
        root.children(super::toolbar::resize_handles(window))
            .when_some(self.app_menu.as_ref(), |root, menu| {
                root.child(self.render_app_menu(menu, window, cx))
            })
    }
}
