use super::input_menu::Host;
use super::{
    Action, Client, Mode, Tabs,
    docks::Side,
    layout::{Axis, Divider, GAP, NEW_TOOL, Rect, STRIP, Tile},
    tip,
};
use crate::i18n::tr;
use gpui::{
    App, Context, MouseButton, MouseDownEvent, MouseMoveEvent, Window, div, prelude::*, px, rgb,
};
use std::borrow::Cow;

#[derive(Clone, Copy)]
pub(super) enum Drag {
    Split(Option<Side>, Divider),
    Dock(Side),
}

#[derive(Default)]
pub(super) struct Geometry {
    /// The space of a tab, without the docks.
    pub(super) center: Rect,
    pub(super) empty_center: Option<Rect>,
    pub(super) panes: Vec<(u64, Rect)>,
    pub(super) docks: Vec<(Side, u64, Rect)>,
    handles: Vec<(Rect, Drag)>,
}

impl Client {
    pub(crate) fn footer_grip(&self, cx: &Context<Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let owner = self.tabs.upgrade()?;
        let tabs = owner.read(cx);
        if tabs.geometry.panes.len() < 2 || self.handoff.is_some() {
            return None;
        }
        let &(key, _) = tabs
            .pages
            .iter()
            .find(|(_, p)| p.entity_id() == cx.entity_id())?;
        if tabs.has_strip(key) {
            return None;
        }
        let title = super::titles::Header::Terminal(self).default_title();
        let hint = super::pane_drag::drag_hint(&title);
        let ui = crate::theme::Theme::get(cx).ui();
        let grip = div()
            .id("terminal-grip")
            .tooltip(tip(hint))
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .cursor_grab()
            .text_color(rgb(ui.muted))
            .hover(move |s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(crate::icon!("grip-vertical", 16.));
        Some(super::draggable(
            grip,
            super::pane_drag::Source::View(key),
            title,
        ))
    }

    pub(super) fn blur(&mut self, cx: &mut Context<Self>) {
        if self.active {
            self.report_focus(false, cx);
            self.active = false;
            self.program_watch = None;
            self.stop_blink();
            self.acp_offer = None;
            self.grid.cancel_gesture();
            self.ime_check = None;
            self.menu = None;
            self.handoff = None;
            if let Some(speech) = &mut self.speech {
                speech.rest();
            }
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
            self.conversation.hidden_draft(cx).is_some(),
            self.feed.is_some(),
            self.view.watching(),
        )
    }
}

/// Two panes fit into this space.
pub(super) fn divisible(rect: Rect, axis: Axis) -> bool {
    rect.length(axis) >= 2. * axis.minimum() + GAP
}

/// Whether this pane is large enough to divide if the tab fills `space`.
fn has_room(tree: &Tile, space: Rect, key: u64, axis: Axis) -> bool {
    let (mut panes, mut bars) = Default::default();
    tree.arrange(space, &mut panes, &mut bars);
    let members = tree.members(key);
    let mut panes = panes.iter();
    panes.any(|(id, rect)| members.contains(id) && divisible(*rect, axis))
}

/// The tab after this pane left it.
pub(super) fn without(tree: &Tile, pane: u64) -> Tile {
    let mut tree = tree.clone();
    let _ = tree.remove(pane);
    tree
}

impl Tabs {
    pub(super) fn index(&self, id: u64) -> usize {
        self.pages.iter().position(|(sid, _)| *sid == id).unwrap()
    }
    pub(super) fn group_action(&self, i: usize) -> Action {
        Action::Select(self.groups[i].selected)
    }
    pub(super) fn can_zoom(&self) -> bool {
        self.groups
            .get(self.group)
            .is_some_and(|group| matches!(group.tree, Tile::Split { .. }))
    }

    fn unzoomed_panes(&self, w: &Window) -> Cow<'_, [(u64, Rect)]> {
        if self.zoomed.is_some() {
            Cow::Owned(self.arrange(w, None).panes)
        } else {
            Cow::Borrowed(&self.geometry.panes)
        }
    }

    pub(super) fn can_split(&self, axis: Axis, w: &Window) -> bool {
        let Some(group) = self.groups.get(self.group) else {
            return false;
        };
        self.room_for_split(group.selected, axis, w)
    }

    pub(super) fn room_for_split(&self, key: u64, axis: Axis, w: &Window) -> bool {
        let Some(i) = self.tab_with(key) else {
            return false;
        };
        let tree = &self.groups[i].tree;
        let members = tree.members(key);
        let panes = if i == self.group {
            self.unzoomed_panes(w)
        } else {
            Cow::Owned(self.divide(tree).0)
        };
        panes
            .iter()
            .any(|(id, rect)| members.contains(id) && divisible(*rect, axis))
    }

    /// The same for a pane of this window that moves there. In the same tab it
    /// makes room first.
    pub(super) fn room_after_move(&self, pane: u64, key: u64, axis: Axis) -> bool {
        // Beside itself it stays where it is.
        pane == key
            || self.tab_with(key).is_some_and(|i| {
                let tree = without(&self.groups[i].tree, pane);
                has_room(&tree, self.geometry.center, key, axis)
            })
    }

    /// Divide the space of a tab, visible or not, without zoom.
    pub(super) fn divide(&self, tree: &Tile) -> (Vec<(u64, Rect)>, Vec<Divider>) {
        let (mut panes, mut bars) = Default::default();
        tree.arrange(self.geometry.center, &mut panes, &mut bars);
        (panes, bars)
    }

    fn has_strip(&self, key: u64) -> bool {
        self.strip_in(&self.groups[self.group].tree, &self.geometry.panes, key)
    }

    pub(super) fn strip_in(&self, tree: &Tile, panes: &[(u64, Rect)], key: u64) -> bool {
        key == NEW_TOOL
            || self.tools.contains_key(&key)
            || tree.members(key).len() > 1
            || panes
                .iter()
                .any(|(other, _)| *other != key && !self.tools.contains_key(other))
    }

    pub(super) fn content_area(&self, key: u64, mut rect: Rect) -> Rect {
        if self.has_strip(key) {
            rect.y += STRIP;
            rect.h = (rect.h - STRIP).max(0.);
        }
        rect
    }
    pub(super) fn cycle(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let panes = self.unzoomed_panes(w);
        let selected = self.groups.get(self.group).map(|g| g.selected);
        let Some(here) = panes.iter().position(|p| Some(p.0) == selected) else {
            return;
        };
        let step = if reverse { panes.len() - 1 } else { 1 };
        let id = panes[(here + step) % panes.len()].0;
        self.zoomed = None;
        self.panel = None;
        self.select_view(id, w, cx)
    }
    /// A click or command can name a pane that has closed since. It does nothing.
    pub(super) fn select_view(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(group) = self.tab_with(id) else {
            return;
        };
        self.current = self.pages.iter().position(|p| p.0 == id);
        if self.current.is_some() {
            self.last_terminal = Some(id);
        }
        if self.zoomed != Some(id) {
            self.zoomed = None;
        }
        if let Some(previous) = self.groups.get(self.group)
            && !previous.tree.contains(id)
        {
            self.last_tab = Some(previous.selected);
        }
        self.group = group;
        self.groups[self.group].selected = id;
        self.groups[self.group].tree.activate(id);
        self.title(w, cx);
        self.scroll.scroll_to_item(self.group);
        self.refresh_layout(w, cx);
        if let Some(item) = self.tools.get(&id).cloned() {
            return self.focus_tool(&item, w, cx);
        }
        let mut notice = None;
        let client = &self.terminal().1;
        client.update(cx, |page, cx| {
            let activate = !page.active;
            page.active = true;
            if !page.focus.contains_focused(w, cx) {
                if page.conversation.visible() {
                    page.conversation.focus_input(w, cx);
                } else {
                    w.focus(&page.focus, cx);
                }
            }
            if cx.has_global::<crate::theme::LoadNotice>() {
                let crate::theme::LoadNotice(message) = cx.remove_global();
                notice = Some(super::notice::Notice::message(message));
            }
            if activate {
                if page.route.host().is_none() && self.launchers.is_some() {
                    page.program_watch = Some(Client::watch_program(w, cx));
                }
                page.activation(w, cx);
            }
            cx.notify();
        });
    }

    pub(super) fn neighbour(&self, cmd: gladterm_control::Action) -> Option<u64> {
        let group = &self.groups[self.group];
        Self::nearest(&group.tree, &self.geometry.panes, group.selected, cmd)
    }

    pub(super) fn nearest(
        tree: &Tile,
        panes: &[(u64, Rect)],
        from: u64,
        cmd: gladterm_control::Action,
    ) -> Option<u64> {
        use gladterm_control::Action::*;
        let from = panes.iter().find(|p| p.0 == from)?.1;
        let (x, y) = (from.x + from.w / 2., from.y + from.h / 2.);
        panes
            .iter()
            .filter(|(k, _)| tree.contains(*k))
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

    fn drag_split(&mut self, side: Option<Side>, second: u64, fraction: f32) {
        let group = match side {
            Some(side) => self.docks.slots[side as usize].group.as_mut(),
            None => self.groups.get_mut(self.group),
        };
        if !group.is_some_and(|group| group.tree.drag(second, fraction)) {
            self.drag = None;
        }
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
            let mut leaves = Vec::new();
            let mut bars = Vec::new();
            self.docks.slots[side as usize]
                .group
                .as_ref()
                .unwrap()
                .tree
                .arrange(dock, &mut leaves, &mut bars);
            geo.docks
                .extend(leaves.into_iter().map(|(key, r)| (side, key, r)));
            geo.handles.extend(
                bars.into_iter()
                    .map(|b| (b.bar, Drag::Split(Some(side), b))),
            );
            geo.handles.push((gap, Drag::Dock(side)));
        }
        geo.center = center;
        let mut bars = vec![];
        if let Some(id) = zoomed {
            geo.panes.push((id, center));
        } else if let Some(group) = self.groups.get(self.group) {
            group.tree.arrange(center, &mut geo.panes, &mut bars);
        } else {
            geo.empty_center = Some(center);
        }
        geo.handles
            .extend(bars.into_iter().map(|b| (b.bar, Drag::Split(None, b))));
        geo
    }
    // Refresh subscriptions on visibility changes, not on divider motion.
    pub(super) fn refresh_layout(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.sync_sessions(cx);
        if self.panel.as_ref().is_some_and(|panel| {
            panel.lost_view(self.sessions.view.is_some(), self.pages.iter().map(|p| p.0))
        }) {
            self.panel_return = None;
            return self.show(w, cx);
        }
        self.visible_views(w, cx);
        self.follow_programs(w, cx);
        self.reflow(w, cx);
        self.schedule_resume(w, cx);
    }

    pub(super) fn reflow(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.geometry = self.arrange(w, self.zoomed);
        // A new window is vacant until its first tab opens. Leave it alone.
        let vacant = self.is_vacant();
        if vacant && !self.vacant {
            // A move between a tab and a dock is vacant for a moment.
            cx.defer_in(w, Self::close_vacant);
        }
        self.vacant = vacant;
        for (i, (id, client)) in self.pages.iter().enumerate() {
            let area = self
                .geometry
                .panes
                .iter()
                .find(|p| p.0 == *id)
                .map(|p| self.content_area(*id, p.1));
            let page = client.read(cx);
            if page.area == area && !(page.active && Some(i) != self.current) {
                continue;
            }
            client.update(cx, |p, cx| {
                let Some(rect) = area else {
                    return p.rest(w, cx);
                };
                if Some(i) != self.current {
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

    /// `drawn` has the panes of the frame that the click hits.
    fn pointer(
        &mut self,
        drawn: &[(u64, Rect)],
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_typing(w, cx);
        self.click_beside_bars(w, cx);
        if self.dialog.is_some()
            || self.panel.is_some()
            || self.view_menu.is_some()
            || self.input_menu.is_some()
        {
            return;
        }
        let hit = |panes: &[(u64, Rect)]| {
            let pane = panes.iter().find(|(_, rect)| rect.contains(e.position));
            pane.copied()
        };
        let now = hit(&self.geometry.panes);
        if now.is_some_and(|(id, rect)| e.position.y < px(self.content_area(id, rect).y)) {
            return;
        }
        // Another pane has come here since the last frame, for example by a split.
        // The old one must not get the click, as it would take the keyboard too.
        if now.map(|pane| pane.0) != hit(drawn).map(|pane| pane.0) {
            w.prevent_default();
            return cx.stop_propagation();
        }
        let Some((id, rect)) = now else {
            return;
        };
        if let Some(page) = self.terminal_in(id) {
            let height = page.read(cx).plugin_strip_height;
            let bottom = rect.y + rect.h - cx.global::<crate::theme::Preferences>().bar_height();
            if e.position.y >= px(bottom - height) && e.position.y < px(bottom) {
                return;
            }
        }
        let current = id == self.groups[self.group].selected;
        let Some((_, source)) = self.active_page() else {
            if !current {
                if self.tool_composing(cx) {
                    w.prevent_default();
                    cx.stop_propagation();
                } else {
                    self.select_view(id, w, cx);
                }
            }
            return;
        };
        // A footer button targets its own pane without first focusing it.
        let footer = !self.tools.contains_key(&id)
            && e.position.y
                >= px(rect.y + rect.h - cx.global::<crate::theme::Preferences>().bar_height());
        if current && !footer {
            // A dock can own keyboard focus while this tab stays selected.
            if !source.read(cx).focus.contains_focused(w, cx) {
                self.select_view(id, w, cx);
            }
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
                p.request(crate::Handoff::Tab(Action::Select(id)), w, cx)
            });
        } else {
            self.select_view(id, w, cx);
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
                self.set_dock_size(side, extent, w);
            }
            Drag::Split(side, d) => {
                let here = if d.axis == Axis::Across {
                    x - d.parent.x
                } else {
                    y - d.parent.y
                };
                self.drag_split(
                    side,
                    d.second,
                    (here - GAP / 2.) / (d.parent.length(d.axis) - GAP).max(1.),
                );
            }
        }
        self.reflow(w, cx);
    }

    fn end_drag(&mut self, _: &gpui::MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if let Some(Drag::Dock(side) | Drag::Split(Some(side), _)) = self.drag.take() {
            self.dock_changed(side);
        }
        self.title_drag = Default::default();
    }
}

impl Render for Tabs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::speech::listen(window);
        if std::mem::take(&mut self.arriving) {
            // GPUI runs the tasks of a view in the last window that read it
            // while drawing. Read hidden panes too, or theirs would stop when
            // the old window closes.
            for (_, page) in &self.pages {
                page.read(cx);
            }
            for pane in self.docks.panes.values() {
                pane.view.read(cx);
            }
        }
        if !self.drawn {
            self.drawn = true;
            self.focused = window.is_window_active();
            cx.on_next_frame(window, |tabs, _, cx| tabs.sync_board(cx));
        }
        self.settle_sessions(window, cx);
        let walking = self.follow_walk(window, cx);
        let theme = *crate::theme::Theme::get(cx);
        // Each pane paints its own background once. Stacking translucent fills
        // on a tinted window would make the desktop less visible than requested.
        let prefs = cx.global::<crate::theme::Preferences>();
        let pane_background = prefs.pane_background(theme.background.0);
        let font = crate::fonts::Face::Interface.font(prefs);
        let sidebar = self.docks.slots[Side::Left as usize].active().is_some();
        // A strip between two docks is too small for it.
        let vacant = self.is_vacant();
        let center = self.geometry.empty_center;
        let welcome = center.filter(|rect| vacant || rect.w.min(rect.h) >= 260.);
        let welcome = welcome.map(|rect| {
            let actions = Some(super::welcome::workspace_actions(sidebar, cx));
            let original = self
                .wordmark
                .welcome(rect, theme.background, window, cx, actions);
            crate::packages::part(
                crate::packages::Place::EmptyWindow,
                (rect.w - 48., rect.h - 48.),
                cx.weak_entity().into(),
                |cx| self.seen_beside(cx),
                original,
                cx,
            )
        });
        let root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .font(font)
            .when_some(center, |root, rect| {
                root.child(
                    rect.element()
                        .bg(pane_background)
                        .children(welcome)
                        .drag_over::<super::pane_drag::Source>(|s, _, _, cx| {
                            s.bg(gpui::rgba(
                                (crate::theme::Theme::get(cx).accent.0 << 8) | 0x48,
                            ))
                        })
                        .on_drop(
                            cx.listener(|tabs, source: &super::pane_drag::Source, w, cx| {
                                tabs.drop_view(source, None, None, w, cx);
                            }),
                        ),
                )
            })
            .capture_any_mouse_down(cx.listener(|s, _, _, _| s.title_drag = Default::default()))
            .on_mouse_move(cx.listener(Self::drag_move))
            .capture_any_mouse_up(cx.listener(Self::end_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::end_drag));
        let root = self.with_input_menu(root, cx);
        let toolbar = self.toolbar(window, cx);
        let drawn = self.geometry.panes.clone();
        let mut root = root
            .when(
                self.panel.is_none() && (self.active_page().is_none() || self.search.typing()),
                |root| root.track_focus(&self.panel_focus),
            )
            .text_size(crate::theme::ui_text(cx))
            .line_height(px(22.))
            .text_color(rgb(theme.ui().text))
            .capture_key_down(cx.listener(|tabs, e: &gpui::KeyDownEvent, w, cx| {
                if tabs.question_key(e, w, cx) {
                    w.prevent_default();
                    return cx.stop_propagation();
                }
                match tabs.bar_key(e, w, cx) {
                    Some(super::bars::Key::Press) => return,
                    Some(super::bars::Key::Used) => {
                        w.prevent_default();
                        return cx.stop_propagation();
                    }
                    None => {}
                }
                if tabs.launcher_key(e, w, cx) {
                    return;
                }
                if tabs.dialog.is_some() || tabs.panel.is_some() {
                    return;
                }
                if tabs.forward_key(e, w, cx) {
                    w.prevent_default();
                    return cx.stop_propagation();
                }
                if tabs.folder_key(e, w, cx) || tabs.tool_key(e, w, cx) || tabs.retry_key(e, w, cx)
                {
                    return cx.stop_propagation();
                }
                let open = tabs.launcher.anchor.is_some() || tabs.launcher.preview.popup.is_some();
                tabs.launcher = Default::default();
                if open {
                    cx.notify();
                }
                if e.keystroke.key == "escape" && (open || cx.stop_active_drag(w)) {
                    cx.stop_propagation();
                }
            }))
            .capture_any_mouse_down(
                cx.listener(move |tabs, e, w, cx| tabs.pointer(&drawn, e, w, cx)),
            );
        for &(side, key, rect) in &self.geometry.docks {
            root = root.child(self.render_dock(side, key, rect, window, cx));
        }
        for &(id, rect) in &self.geometry.panes {
            let mut pane = div().size_full().relative().flex().flex_col();
            if self.has_strip(id) {
                pane = pane.child(self.pane_strip(id, window, cx));
            }
            if let Some(item) = self.tools.get(&id) {
                pane = pane.child(self.render_tool(item, rect, window, cx));
            } else {
                let client = &self.pages[self.index(id)].1;
                pane = pane.child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(client.clone()),
                );
            }
            if self.geometry.panes.len() > 1 && id == self.groups[self.group].selected {
                pane = pane.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .border_1()
                        .border_t_2()
                        .border_color(rgb(theme.accent.0)),
                );
            }
            let place = rect.element().id(("pane", id));
            root = root.child(
                self.pane_bar(place, self.tools.get(&id), Some(id))
                    .child(self.drop_area(id, rect, pane, cx)),
            );
        }
        for (i, &(rect, drag)) in self.geometry.handles.iter().enumerate() {
            let (axis, hint) = match drag {
                Drag::Dock(s) => (
                    s.axis(),
                    tr("Drag to resize. Double-click to reset the dock."),
                ),
                Drag::Split(_, d) => (
                    d.axis,
                    tr("Drag to resize. Double-click to balance this split."),
                ),
            };
            root = root.child(
                rect.element()
                    .id(("divider", i))
                    .role(gpui::Role::Splitter)
                    .aria_label(tr("Resize"))
                    .bg(rgb(theme.divider().0))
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
                                    Drag::Split(side, divider) => {
                                        t.drag_split(side, divider.second, 0.5);
                                    }
                                    Drag::Dock(side) => {
                                        let dock = &mut t.docks.slots[side as usize];
                                        dock.size = dock.usual_size();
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
        // An overlay owns input above the same live workspace as a normal frame.
        root.child(toolbar)
            .child(div().absolute().track_focus(&self.nowhere))
            .map(|root| Self::take_files(root, cx))
            .children(super::toolbar::window_edges(window, cx))
            .child(crate::platform::window::hover_end())
            .children(self.after_plugins(cx))
            .when_some(self.notice.as_ref(), |root, notice| {
                root.child(self.render_notice(notice, cx))
            })
            .when_some(
                self.launcher.anchor.filter(|_| !cx.has_active_drag()),
                |root, anchor| root.child(self.render_launcher(anchor, window, cx)),
            )
            .when_some(
                self.launcher
                    .preview
                    .popup
                    .as_ref()
                    .filter(|_| !cx.has_active_drag()),
                |root, popup| root.child(self.render_popup(popup, None, window, cx)),
            )
            .when_some(self.view_menu.as_ref(), |root, menu| {
                root.child(self.render_view_menu(menu, window, cx))
            })
            .when_some(self.panel.as_ref(), |root, panel| {
                root.child(self.render_panel(panel, cx))
            })
            .children(self.dialog.clone())
            .children(self.cross_highlight(window, cx))
            .children(self.incoming_highlight(window, cx))
            .children(self.render_question(window, cx))
            .children(walking.then(super::bars::end_of_stops))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_that_moves_within_its_tab_makes_room_first() {
        let mut tree = Tile::Pane(1);
        tree.split(1, 2, Axis::Across, false);
        let space = Rect {
            w: 600.,
            h: 600.,
            ..Rect::default()
        };
        assert!(!has_room(&tree, space, 1, Axis::Across));
        assert!(has_room(&without(&tree, 2), space, 1, Axis::Across));
        // A pane of another tab changes nothing here.
        assert!(!has_room(&without(&tree, 3), space, 1, Axis::Across));
    }
}
