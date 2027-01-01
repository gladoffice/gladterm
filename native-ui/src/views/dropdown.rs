//! The menu at the end of the Editor toolbar. Hovering shows it without taking focus.
//! A click or the shortcut focuses its view, so the arrow keys reach the menu.
use super::browser::{Action, CONTAINING, Menu, OPEN_EXTERNAL, PROPERTIES, tool_icon};
use super::multi::Batch;
use super::{Div, Entry, Kind, UiColors, Views, bookmarks, tr};
use crate::context_menu::{Actions, MENU_MARGIN, matches_shortcut};
use crate::i18n::shortcut;
use gpui::{
    Anchor, App, Bounds, Context, FocusHandle, KeyDownEvent, MouseButton, Pixels, Task, Window,
    anchored, deferred, point, prelude::*, px, rgb,
};
use std::{cell::Cell, rc::Rc, time::Duration};

const SHORTCUT: &str = "Alt+M";

/// Where a menu came from. A focused one returns focus when it closes.
pub(super) enum Place {
    Pointer,
    Hover,
    Focused(Option<FocusHandle>),
}

#[derive(Default)]
pub(super) struct Dropdown {
    /// The toolbar from its first to its last control, which limits the width.
    bar: Rc<Cell<Bounds<Pixels>>>,
    over_button: bool,
    over_popup: bool,
    transition: Option<Task<()>>,
}

impl Views {
    /// The bar ends at the edge of the pane.
    pub(super) fn bar_width(&self) -> Pixels {
        self.dropdown.bar.get().size.width
    }

    /// Where a menu opened with the keyboard starts.
    pub(super) fn below_bar(&self) -> gpui::Point<Pixels> {
        self.dropdown.bar.get().bottom_left() + point(px(0.), px(4.))
    }

    /// Add the button as the last control of `bar`.
    pub(super) fn menu_button(&self, bar: Div, ui: UiColors, cx: &Context<Self>) -> Div {
        let open = self
            .menu
            .as_ref()
            .is_some_and(|menu| !matches!(menu.place, Place::Pointer));
        self.measured(
            bar.child(
                tool_icon("Menu", crate::icon!("menu", 16.), ui)
                    .aria_expanded(open)
                    .aria_keyshortcuts(crate::platform::shortcuts::words(shortcut(SHORTCUT)))
                    .when(open, |s| s.bg(rgb(ui.hover)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_hover(cx.listener(|v, over: &bool, w, cx| {
                        v.dropdown.over_button = *over;
                        v.hover_dropdown(w, cx);
                    }))
                    .on_click(cx.listener(|v, _, w, cx| v.toggle_dropdown(w, cx))),
            ),
        )
    }

    /// Remember where the bar is from its first to its last control.
    pub(super) fn measured(&self, bar: Div) -> Div {
        let bounds = self.dropdown.bar.clone();
        bar.on_children_prepainted(move |children, w, _| {
            if let (Some(first), Some(last)) = (children.first(), children.last()) {
                let bar = first.union(last);
                if bounds.replace(bar).size.width != bar.size.width {
                    w.request_animation_frame();
                }
            }
        })
    }

    fn hover_dropdown(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dropdown.transition = None;
        let open = match &self.menu {
            None => false,
            Some(menu) if matches!(menu.place, Place::Hover) => true,
            Some(_) => return,
        };
        let over = self.dropdown.over_button || self.dropdown.over_popup;
        if over == open {
            return;
        }
        // Passing over the button opens nothing, and a diagonal move into the
        // popup can leave both for a moment.
        let delay = Duration::from_millis(if over { 180 } else { 250 });
        self.dropdown.transition = Some(cx.spawn_in(w, async move |this, cx| {
            loop {
                async_io::Timer::after(delay).await;
                let wait = this.update_in(cx, |v, w, cx| {
                    let at = w.mouse_position();
                    if !over && v.menu.as_ref().is_some_and(|m| m.actions.in_submenu(at)) {
                        return true;
                    }
                    if !over {
                        v.menu = None;
                    } else if v.menu.is_none() && w.is_window_hovered() && !cx.has_active_drag() {
                        v.open_dropdown(Place::Hover, cx);
                    }
                    cx.notify();
                    false
                });
                if !wait.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn open_dropdown(&mut self, place: Place, cx: &App) {
        let Some(file) = &self.file else {
            return;
        };
        let mut rows = vec![
            (OPEN_EXTERNAL, Action::Default(file.clone())),
            ("Show in Files pane", Action::Show(file.clone())),
            (CONTAINING, Action::Containing(file.clone())),
        ];
        if self.editing_picture() {
            rows.insert(0, ("Save as…", Action::SaveAs));
        }
        let mut actions = Actions::new(Default::default(), vec![]);
        for (label, action) in rows {
            actions.push(tr(label), "", Some(action));
        }
        let (label, edit) = bookmarks::change_of(bookmarks::List::Files, file, cx);
        actions.push(label, "", Some(Action::Bookmark(edit)));
        let mut divider = true;
        if crate::checksums::named_like_one(file) {
            let row = actions.push(tr("Verify checksums…"), "", Some(Action::Verify));
            row.divider = std::mem::take(&mut divider);
        }
        for (label, _, action) in PROPERTIES {
            let row = actions.push(tr(label), "", Some(action.clone()));
            row.divider = std::mem::take(&mut divider);
        }
        let entry = Entry {
            inode: 0,
            details: None,
            path: file.clone(),
            is_dir: false,
            link: false,
        };
        self.dropdown.over_popup = false;
        self.menu = Some(Menu {
            entries: Batch::from([entry]),
            actions,
            place,
        });
    }

    fn toggle_dropdown(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dropdown.transition = None;
        if let Some(menu) = &self.menu
            && matches!(menu.place, Place::Focused(_))
        {
            return self.menu_command(None, w, cx);
        }
        let place = Place::Focused(crate::button::keyboard(w, cx));
        if let Some(focus) = self.editor_focus().or_else(|| self.pane_focus.clone()) {
            w.focus(&focus, cx);
        }
        self.open_dropdown(place, cx);
        cx.notify();
    }

    /// Whether the key was used, or None to let an open menu handle it.
    pub(super) fn dropdown_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<bool> {
        let available =
            self.kind == Kind::Editor && self.file.is_some() && !self.editor_composing(cx);
        let context = matches!(&self.menu, Some(menu) if matches!(menu.place, Place::Pointer));
        if available
            && !context
            && !crate::platform::input::types_character(e, cx)
            && matches_shortcut(e, SHORTCUT)
        {
            if !e.is_held {
                self.toggle_dropdown(w, cx);
            }
            return Some(true);
        }
        if !matches!(self.menu.as_ref()?.place, Place::Hover) {
            return None;
        }
        // The pointer may only be resting here while the user types.
        self.menu = None;
        cx.notify();
        Some(e.keystroke.key == "escape")
    }

    /// The open menu, at the pointer or attached to its toolbar.
    pub(super) fn popup(&self, cx: &Context<Self>) -> Option<gpui::AnyElement> {
        let menu = self.menu.as_ref()?;
        if matches!(menu.place, Place::Pointer) {
            return Some(
                menu.actions
                    .render(cx, Self::menu_command)
                    .into_any_element(),
            );
        }
        let bar = self.dropdown.bar.get();
        let rows = menu
            .actions
            .rows(cx, Self::menu_command)
            .min_w(px(180.).min(bar.size.width))
            .max_w(bar.size.width)
            .on_hover(cx.listener(|v, over: &bool, w, cx| {
                v.dropdown.over_popup = *over;
                v.hover_dropdown(w, cx);
            }))
            .on_mouse_down_out(cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                // The button closes its own menu on click.
                let inside = |menu: &Menu| menu.actions.in_submenu(e.position);
                if !v.dropdown.over_button && !v.menu.as_ref().is_some_and(inside) {
                    v.menu_command(None, w, cx);
                }
            }));
        let popup = anchored()
            .attach(bar, Anchor::BottomRight)
            .anchor(Anchor::TopRight)
            .offset(point(px(0.), px(4.)))
            .snap_to_window_with_margin(MENU_MARGIN)
            .child(rows);
        Some(deferred(popup).with_priority(4).into_any_element())
    }
}
