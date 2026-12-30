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
    views::{Batch, Offer},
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

// File drags share GPUI's drag loop, but never move a view to another window.
pub(super) struct WorkspaceDrag(pub Option<gpui::WindowId>);
impl gpui::Global for WorkspaceDrag {}

pub(super) fn moving(w: &Window, cx: &App) -> bool {
    cx.has_active_drag()
        && cx
            .try_global::<WorkspaceDrag>()
            .is_some_and(|d| d.0 == Some(w.window_handle().window_id()))
}

pub(crate) fn draggable<T: 'static>(el: Stateful<Div>, source: T, title: String) -> Stateful<Div> {
    let title = SharedString::from(title);
    let offer = (&source as &dyn std::any::Any)
        .is::<Batch>()
        .then(|| std::rc::Rc::new(std::cell::Cell::new(None)));
    let prepared = offer.clone();
    el.on_drag(source, move |value, cursor, w, cx| {
        if let Some(offer) = &offer {
            let entries = (value as &dyn std::any::Any)
                .downcast_ref::<Batch>()
                .unwrap();
            offer.set(Some(Offer::prepare(entries, cx)));
        }
        let pane = std::any::TypeId::of::<T>() == std::any::TypeId::of::<Source>();
        cx.set_global(WorkspaceDrag(pane.then(|| w.window_handle().window_id())));
        cx.new(|cx| {
            if pane {
                super::cross_window::clear_on_release(cx);
            }
            Preview {
                title: title.clone(),
                cursor,
            }
        })
    })
    .external_drag_payload::<T>(move |value, w, cx| {
        let value: &dyn std::any::Any = value;
        if let Some(prepared) = &prepared {
            return prepared.take()?.payload(cx);
        }
        let source = value.downcast_ref::<Source>()?;
        super::cross_window::start(source.clone(), false, w, cx)
    })
}

// The header always accepts tabs. Over the content, prefer the nearest edge
// in proportion to the pane size so narrow and wide panes behave alike.
pub(super) fn target(area: Rect, pointer: Point<Pixels>) -> Option<(Axis, bool)> {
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

fn drop_highlight(
    area: Rect,
    content: Rect,
    cx: &App,
) -> impl Fn(StyleRefinement, &Window) -> StyleRefinement + Copy + use<> {
    let tint = rgba((Theme::get(cx).accent.0 << 8) | 0x48);
    move |s: StyleRefinement, w: &Window| {
        let s = s.border_color(tint);
        match target(content, w.mouse_position()) {
            Some((Axis::Across, true)) => s.border_l(px(area.w / 2.)),
            Some((Axis::Across, false)) => s.border_r(px(area.w / 2.)),
            Some((Axis::Down, true)) => s.border_t(px(area.h / 2.)),
            Some((Axis::Down, false)) => s.border_b(px(area.h / 2.)),
            None => s.bg(tint),
        }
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
            let scroll = scroll.read(cx).clone();
            return self.tool_header(None, items, selected, &scroll, w, cx);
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
            let (text, named) = match self.tools.get(&id) {
                Some(item) => (item.tab_text(cx), matches!(item, Item::Agent(..))),
                None => (Some(title.clone()), true),
            };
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
                .map(|s| match named {
                    true => s.w(px(148.)).min_w(px(104.)),
                    false => s.flex_none(),
                })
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
                    MouseButton::Right,
                    cx.listener(move |tabs, e: &gpui::MouseDownEvent, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        tabs.pane_menu(id, e.position, w, cx);
                    }),
                )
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
                .child(header.mark().icon())
                .children(text.map(|text| {
                    let text = div().min_w_0().truncate().child(text);
                    text.when(named, |s| s.flex_1())
                }))
                .child(
                    crate::button::reach(div().id(("close-pane-tab", id)))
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
            let tab = draggable(tab, Source::View(id), title);
            let strip = scroll.read(cx).clone();
            row = row.child(super::bars::reach_tab(
                tab,
                ("pane-stop", id),
                index,
                &strip,
                w,
                cx,
            ));
        }
        div().flex_none().h(px(STRIP)).bg(rgb(ui.panel)).child(row)
    }

    pub(super) fn single_tab(&self, id: u64) -> bool {
        self.groups
            .iter()
            .any(|g| matches!(g.tree, Tile::Pane(key) if key == id))
    }

    fn dock_tool<'a>(&'a self, source: &'a Source) -> Option<&'a Item> {
        match source {
            Source::View(key) => self.tools.get(key),
            Source::Pinned(item) => self.docks.edge(item).map(|_| item),
        }
    }

    pub(super) fn dock_drop_area(
        &self,
        side: Side,
        key: u64,
        area: Rect,
        cx: &Context<Self>,
    ) -> Div {
        let content = Rect {
            y: area.y + STRIP,
            h: area.h - STRIP,
            ..area
        };
        let owner = cx.entity();
        let top = owner.clone();
        let highlight = drop_highlight(area, content, cx);
        let allowed = move |tabs: &Self, item: Option<&Item>, w: &Window| {
            item.and_then(|v| tabs.dock_target(side, key, v, target(content, w.mouse_position())))
        };
        let single = |tabs: &Self, id| {
            tabs.single_tab(id)
                .then(|| tabs.tools.get(&id).cloned())
                .flatten()
        };
        div()
            .absolute()
            .inset_0()
            .drag_over::<Source>(move |s, src, w, cx| {
                let t = owner.read(cx);
                if allowed(t, t.dock_tool(src), w).is_some() {
                    highlight(s, w)
                } else {
                    s.cursor(gpui::CursorStyle::OperationNotAllowed)
                }
            })
            .drag_over::<TabDrag>(move |s, src, w, cx| {
                let t = top.read(cx);
                if allowed(t, single(t, src.0).as_ref(), w).is_some() {
                    highlight(s, w)
                } else {
                    s.cursor(gpui::CursorStyle::OperationNotAllowed)
                }
            })
            .on_drop(cx.listener(move |t, src: &Source, w, cx| {
                if let Some(item) = t.dock_tool(src).cloned()
                    && let Some(anchor) = allowed(t, Some(&item), w)
                {
                    t.drop_tool(
                        side,
                        item,
                        anchor,
                        target(content, w.mouse_position()),
                        w,
                        cx,
                    );
                }
            }))
            .on_drop(cx.listener(move |t, src: &TabDrag, w, cx| {
                if let Some(item) = single(t, src.0)
                    && let Some(anchor) = allowed(t, Some(&item), w)
                {
                    t.drop_tool(
                        side,
                        item,
                        anchor,
                        target(content, w.mouse_position()),
                        w,
                        cx,
                    );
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
        let highlight = drop_highlight(area, content, cx);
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
