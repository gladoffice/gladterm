//! Pane tabs and drop targets use the same window keys as the split tree.
use super::{
    Action, Close, Tabs,
    docks::{Item, Side},
    layout::{Axis, Rect, STRIP, Tile},
    tip,
    toolbar::{TabDrag, target_tab},
};
use crate::{
    i18n::{msg, tr},
    theme::{Theme, ui_text},
};
use gpui::{
    App, Context, Div, MouseButton, Pixels, Point, Role, ScrollHandle, SharedString, Stateful,
    StyleRefinement, Window, div, prelude::*, px, rgb, rgba,
};

#[derive(Clone)]
pub(super) enum Source {
    View(u64),
    Pinned(Item),
}

pub(super) fn drag_hint(title: &str) -> String {
    msg(
        "{}    ·    Drag to an edge to split or to the center to group tabs",
        &[&title],
    )
}

struct Preview {
    title: SharedString,
    cursor: Point<Pixels>,
}

pub(super) fn drag_preview(title: SharedString, cursor: Point<Pixels>, cx: &App) -> Div {
    let accent = Theme::get(cx).accent;
    div().relative().child(
        div()
            .absolute()
            .left(cursor.x + px(10.))
            .top(cursor.y + px(14.))
            .px_3()
            .py_1()
            .w(px(180.))
            .truncate()
            .rounded_md()
            .shadow_md()
            .font(crate::fonts::Face::Interface.current(cx))
            .text_size(ui_text(cx))
            .bg(rgb(accent.0))
            .text_color(rgb(accent.ink(0xffffff)))
            .child(title),
    )
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        drag_preview(self.title.clone(), self.cursor, cx)
    }
}

pub(crate) fn draggable<T: 'static>(el: Stateful<Div>, source: T, title: String) -> Stateful<Div> {
    let title = SharedString::from(title);
    el.on_drag(source, move |_, cursor, _, cx| {
        cx.new(|_| Preview {
            title: title.clone(),
            cursor,
        })
    })
}

// The header always accepts tabs. Over the content, prefer the nearest edge
// in proportion to the pane size so narrow and wide panes behave alike.
fn target(area: Rect, pointer: Point<Pixels>) -> Option<(Axis, bool)> {
    let y = f32::from(pointer.y) - area.y;
    if y < 0. {
        return None;
    }
    let x = (f32::from(pointer.x) - area.x) / area.w - 0.5;
    let y = y / area.h - 0.5;
    if x.abs().max(y.abs()) < 0.25 {
        None
    } else if x.abs() > y.abs() {
        Some((Axis::Across, x < 0.))
    } else {
        Some((Axis::Down, y < 0.))
    }
}

impl Tabs {
    pub(super) fn pane_strip(&self, key: u64, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let group = &self.groups[self.group];
        let members = group.tree.members(key);
        let ui = Theme::get(cx).ui();
        let scroll = w.use_keyed_state(("pane-scroll", key), cx, |_, _| {
            let scroll = ScrollHandle::new();
            scroll.scroll_to_item(members.iter().position(|&id| id == key).unwrap());
            scroll
        });
        if let Some(items) = members
            .iter()
            .map(|id| self.tools.get(id))
            .collect::<Option<Vec<_>>>()
        {
            let selected = members.iter().position(|&id| id == key).unwrap();
            return self.tool_header(None, items, selected, scroll.read(cx), cx);
        }
        let mut row = div()
            .id(("pane-tabs", key))
            .role(Role::TabList)
            .aria_label(tr("Tabs"))
            .aria_size_of_set(members.len())
            .flex()
            .size_full()
            .overflow_x_scroll()
            .track_scroll(scroll.read(cx))
            .text_size(ui_text(cx));
        for (index, &id) in members.iter().enumerate() {
            let header = self.view_header(id, cx);
            let title = header.default_title();
            let close = if self.tools.contains_key(&id) {
                tr("Close view")
            } else {
                tr("Close pane")
            };
            let select = move || Action::Select(id);
            let close_action = move || Action::Close(Close::Pane(id));
            let tab = div()
                .id(("pane-tab", id))
                .when(self.tools.contains_key(&id), |tab| {
                    tab.font(crate::fonts::Face::Pane.current(cx))
                        .text_size(crate::theme::pane_text(cx))
                })
                .role(Role::Tab)
                .aria_label(title.clone())
                .aria_selected(id == key)
                .aria_position_in_set(index)
                .map(|s| target_tab(s, select(), w, cx))
                .tooltip(tip(drag_hint(&title)))
                .flex()
                .items_center()
                .w(px(148.))
                .min_w(px(104.))
                .h_full()
                .gap(px(6.))
                .pl(px(9.))
                .pr(px(6.))
                .text_color(rgb(ui.muted))
                .when(id == key, |s| {
                    s.bg(rgb(ui.selected))
                        .border_b_2()
                        .border_color(rgb(if group.selected == key {
                            ui.accent
                        } else {
                            ui.border
                        }))
                        .text_color(rgb(ui.text))
                })
                .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |tabs, _, w, cx| {
                        w.prevent_default();
                        tabs.choose_action(close_action(), w, cx);
                    }),
                )
                .on_click(cx.listener(move |tabs, _, w, cx| {
                    tabs.choose_action(select(), w, cx);
                }))
                .child(header.pane_mark())
                .child(div().flex_1().min_w_0().truncate().child(title.clone()))
                .child(
                    div()
                        .id(("close-pane-tab", id))
                        .role(Role::Button)
                        .aria_label(close)
                        .aria_description(title.clone())
                        .map(|s| target_tab(s, close_action(), w, cx))
                        .tooltip(tip(close))
                        .size(px(22.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .hover(|s| s.bg(rgb(ui.field)).text_color(rgb(ui.error)))
                        .on_mouse_down(MouseButton::Left, |_, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |tabs, _, w, cx| {
                            cx.stop_propagation();
                            tabs.choose_action(close_action(), w, cx);
                        }))
                        .child(crate::icon!("x", 14.)),
                );
            row = row.child(draggable(tab, Source::View(id), title));
        }
        div().flex_none().h(px(STRIP)).bg(rgb(ui.panel)).child(row)
    }

    pub(super) fn single_tab(&self, id: u64) -> bool {
        self.groups
            .iter()
            .any(|g| matches!(g.tree, Tile::Pane(key) if key == id))
    }

    // Only a tool can change scope. A top-level drag owns the whole tree,
    // so never pull a selected tool out of a larger group in that gesture.
    fn dock_tool<'a>(&'a self, source: &'a Source, side: Side) -> Option<&'a Item> {
        match source {
            Source::View(key) => self.tools.get(key),
            Source::Pinned(item) => self
                .docks
                .edge(item)
                .filter(|from| *from != side)
                .map(|_| item),
        }
    }

    pub(super) fn dock_drop_area(&self, side: Side, cx: &Context<Self>) -> Div {
        let owner = cx.entity();
        let top = owner.clone();
        let tint = rgba((Theme::get(cx).accent.0 << 8) | 0x48);
        let highlight = move |s: StyleRefinement, allowed| {
            if allowed {
                s.bg(tint)
            } else {
                s.cursor(gpui::CursorStyle::OperationNotAllowed)
            }
        };
        let single_tool = |tabs: &Self, id| tabs.tools.contains_key(&id) && tabs.single_tab(id);
        div()
            .absolute()
            .inset_0()
            .drag_over::<Source>(move |s, source, _, cx| {
                highlight(s, owner.read(cx).dock_tool(source, side).is_some())
            })
            .drag_over::<TabDrag>(move |s, drag, _, cx| {
                highlight(s, single_tool(top.read(cx), drag.0))
            })
            .on_drop(cx.listener(move |tabs, source: &Source, w, cx| {
                if let Some(item) = tabs.dock_tool(source, side).cloned() {
                    tabs.place_fixed(item, side, w, cx);
                }
            }))
            .on_drop(cx.listener(move |tabs, drag: &TabDrag, w, cx| {
                if single_tool(tabs, drag.0) {
                    tabs.place_fixed(tabs.tools[&drag.0].clone(), side, w, cx);
                }
            }))
    }

    pub(super) fn drop_area(&self, key: u64, area: Rect, body: Div, cx: &Context<Self>) -> Div {
        if !cx.has_active_drag() {
            return body;
        }
        let content = self.content_area(key, area);
        let destination = move |tabs: &Self, source: &Source, w: &Window| {
            if let Source::View(id) = source {
                let members = tabs.groups[tabs.group].tree.members(key);
                if members.contains(id) {
                    // A tab can split out of its own stack. Anchor the split
                    // to a sibling that remains after the move.
                    target(content, w.mouse_position())?;
                    return members.iter().copied().find(|other| other != id);
                }
            }
            Some(key)
        };
        let single_tab =
            move |tabs: &Self, drag: &TabDrag| drag.0 != key && tabs.single_tab(drag.0);
        let owner = cx.entity();
        let top = owner.clone();
        let tint = rgba((Theme::get(cx).accent.0 << 8) | 0x48);
        let highlight = move |s: StyleRefinement, w: &Window| {
            let s = s.border_color(tint);
            match target(content, w.mouse_position()) {
                Some((Axis::Across, true)) => s.border_l(px(area.w / 2.)),
                Some((Axis::Across, false)) => s.border_r(px(area.w / 2.)),
                Some((Axis::Down, true)) => s.border_t(px(area.h / 2.)),
                Some((Axis::Down, false)) => s.border_b(px(area.h / 2.)),
                None => s.bg(tint),
            }
        };
        // Keep the drop targets in Files reachable. GPUI dispatches a drop
        // only to handlers for the dragged type.
        let overlay = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .drag_over::<Source>(move |s, source, w, cx| {
                if destination(owner.read(cx), source, w).is_some() {
                    highlight(s, w)
                } else {
                    s
                }
            })
            .drag_over::<TabDrag>(move |s, drag, w, cx| {
                if single_tab(top.read(cx), drag) {
                    highlight(s, w)
                } else {
                    s
                }
            })
            .on_drop(cx.listener(move |tabs, source: &Source, w, cx| {
                if let Some(dest) = destination(tabs, source, w) {
                    tabs.place_view(
                        source.clone(),
                        Some(dest),
                        target(content, w.mouse_position()),
                        w,
                        cx,
                    );
                }
            }))
            .on_drop(cx.listener(move |tabs, drag: &TabDrag, w, cx| {
                if single_tab(tabs, drag) {
                    tabs.place_view(
                        Source::View(drag.0),
                        Some(key),
                        target(content, w.mouse_position()),
                        w,
                        cx,
                    );
                }
            }));
        body.child(overlay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_on_a_header_or_center_groups_tabs_and_edges_split() {
        let area = Rect {
            x: 90.,
            y: 58. + STRIP,
            w: 600.,
            h: 400.,
        };
        let drop_at = |x, y| target(area, gpui::point(px(area.x + x), px(area.y + y)));
        assert_eq!(drop_at(3., -15.), None);
        assert_eq!(drop_at(300., 200.), None);
        assert_eq!(drop_at(40., 200.), Some((Axis::Across, true)));
        assert_eq!(drop_at(560., 200.), Some((Axis::Across, false)));
        assert_eq!(drop_at(300., 20.), Some((Axis::Down, true)));
        assert_eq!(drop_at(300., 380.), Some((Axis::Down, false)));
    }
}
