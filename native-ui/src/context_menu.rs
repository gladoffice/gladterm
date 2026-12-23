//! Clipboard commands use the same editor and PTY paths as keyboard shortcuts.
//! Keep the selected text at right click, since output can stream under the menu.
use crate::{
    Client, Mode,
    i18n::{shortcut, tr},
    theme::{Color, Theme},
};
use gpui::{
    App, ClipboardItem, Context, Div, EntityInputHandler, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Point, Role, ScrollHandle, SharedString, Stateful, Window, anchored,
    deferred, div, prelude::*, px, rgb,
};

pub fn popup(cx: &App) -> Div {
    let ui = Theme::get(cx).ui();
    div()
        .flex()
        .flex_col()
        .p_1()
        .rounded_lg()
        .shadow_lg()
        .border_1()
        .border_color(rgb(ui.border))
        .bg(rgb(ui.popup))
        .font(crate::fonts::Face::Interface.current(cx))
        .text_size(crate::theme::ui_text(cx))
        .text_color(rgb(Color(ui.popup).ink(0xe5edfa)))
}

pub fn row(
    label: &'static str,
    key: impl Into<gpui::SharedString>,
    selected: bool,
    enabled: bool,
    harness: Option<crate::chat::Harness>,
    cx: &App,
) -> Stateful<Div> {
    let mark = harness.map(|h| h.mark(17.));
    menu_row(
        tr(label).into(),
        key.into(),
        selected,
        enabled,
        false,
        mark,
        cx,
    )
    .id(label)
}

pub(crate) fn menu_row(
    label: SharedString,
    key: SharedString,
    selected: bool,
    enabled: bool,
    wrap: bool,
    mark: Option<Div>,
    cx: &App,
) -> Div {
    let ui = Theme::get(cx).ui();
    div()
        .flex()
        .items_center()
        .justify_between()
        .map(|s| {
            if wrap {
                s.min_h(px(32.)).py_1()
            } else {
                s.h(px(32.))
            }
        })
        .px_3()
        .rounded_md()
        .when(selected, |s| {
            s.bg(rgb(ui.selected)).text_color(rgb(ui.text))
        })
        .when(enabled, |s| {
            s.cursor_pointer()
                .hover(move |s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
        })
        .when(!enabled, |s| s.opacity(0.52))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .children(mark.map(|mark| mark.mr_2()))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .when(!wrap, |s| s.truncate())
                .child(label),
        )
        .child(
            div()
                .text_size(crate::theme::ui_text(cx))
                .opacity(0.78)
                .flex_none()
                .ml_2()
                .child(key),
        )
}

#[derive(Clone, Copy)]
enum Command {
    Copy,
    Quote,
    Paste,
}

type Entry<C> = (&'static str, &'static str, Option<C>);

pub(crate) struct Menu {
    selection: String,
    actions: Actions<Command>,
}

pub(crate) struct Actions<C> {
    position: Point<Pixels>,
    items: Vec<Item<C>>,
    cursor: Option<usize>,
    scroll: ScrollHandle,
    pub width: f32,
}

pub(crate) struct Item<C> {
    label: SharedString,
    shortcut: SharedString,
    command: Option<C>,
    pub divider: bool,
    pub checked: bool,
    pub danger: bool,
}

/// Compare with a shortcut written in the code.
pub(crate) fn matches_shortcut(e: &KeyDownEvent, keys: &'static str) -> bool {
    matches_label(e, shortcut(keys))
}

fn matches_label(e: &KeyDownEvent, shortcut: &str) -> bool {
    let mut modifiers = gpui::Modifiers::default();
    let mut key = shortcut;
    while let Some((prefix, rest)) = key.split_once('+') {
        modifiers |= match prefix {
            "Ctrl" => gpui::Modifiers::control(),
            "Cmd" => gpui::Modifiers::command(),
            "Alt" | "Option" => gpui::Modifiers::alt(),
            "Shift" => gpui::Modifiers::shift(),
            _ => return false,
        };
        key = rest;
    }
    !key.is_empty()
        && e.keystroke.modifiers == modifiers
        && e.keystroke.key.eq_ignore_ascii_case(key)
}

pub(crate) const MENU_MARGIN: Pixels = px(6.);

#[derive(IntoElement)]
pub(crate) struct Panel {
    pub panel: Stateful<Div>,
    pub scroll: ScrollHandle,
    pub width: Pixels,
}

impl RenderOnce for Panel {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = w.viewport_size();
        let margin = MENU_MARGIN * 2.;
        self.panel
            .w(self.width.min(size.width - margin))
            .max_h(size.height - margin)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(crate::scrollbar::vertical(&self.scroll, cx))
    }
}

impl Client {
    fn open_menu(
        &mut self,
        selection: String,
        items: Vec<Entry<Command>>,
        event: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.prevent_default();
        cx.stop_propagation();
        if self.composing(cx) {
            return self.status(crate::COMPOSING, cx);
        }
        self.menu = Some(Box::new(Menu {
            selection,
            actions: Actions::new(event.position, items),
        }));
        cx.notify();
    }

    pub(crate) fn grid_menu(
        &mut self,
        selected: Option<String>,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut items = vec![(
            "Copy",
            "Ctrl+Shift+C",
            selected.is_some().then_some(Command::Copy),
        )];
        if !self.view.watching() && (matches!(self.mode, Mode::Terminal) || self.original_active())
        {
            items.push(("Paste", "Ctrl+Shift+V", Some(Command::Paste)));
        }
        self.open_menu(selected.unwrap_or_default(), items, e, w, cx);
    }

    pub(crate) fn document_menu(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.selected_chat_text();
        if !text.is_empty() {
            let mut items = vec![("Copy", "Ctrl+C", Some(Command::Copy))];
            if self.conversation.editable_text(cx).is_ok() {
                items.push(("Quote", "", Some(Command::Quote)));
            }
            self.open_menu(text, items, e, w, cx);
        }
    }

    /// Menu navigation, especially Return, must never reach the shell or submit a draft.
    pub(crate) fn menu_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let menu = self.menu.as_mut().unwrap();
        cx.stop_propagation();
        w.prevent_default();
        if let Some(action) = menu.actions.key(e) {
            self.menu_command(action, w, cx);
        }
        cx.notify();
    }

    fn menu_command(
        &mut self,
        action: Option<Command>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.menu.take() else { return };
        cx.notify();
        match action {
            Some(Command::Copy) => {
                cx.write_to_clipboard(ClipboardItem::new_string(menu.selection));
                self.status("Copied selected text.", cx);
            }
            Some(Command::Quote) => {
                if let Err(e) = self.conversation.insert_quote(&menu.selection, window, cx) {
                    self.status(e, cx);
                }
            }
            Some(Command::Paste) => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.paste(item, window, cx);
                }
            }
            _ => {}
        }
    }
}

impl Menu {
    pub(crate) fn render(&self, cx: &Context<Client>) -> impl IntoElement + use<> {
        self.actions.render(cx, Client::menu_command)
    }
}

impl<C: Clone + 'static> Actions<C> {
    pub(crate) fn new(position: Point<Pixels>, items: Vec<Entry<C>>) -> Self {
        let mut menu = Self {
            position,
            items: Vec::with_capacity(items.len()),
            cursor: None,
            scroll: ScrollHandle::new(),
            width: 250.,
        };
        menu.group(items);
        menu
    }

    pub(crate) fn wide(position: Point<Pixels>) -> Self {
        Self {
            width: 350.,
            ..Self::new(position, vec![])
        }
    }

    pub(crate) fn push(
        &mut self,
        label: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
        command: Option<C>,
    ) -> &mut Item<C> {
        self.items.push(Item::new(label, shortcut, command));
        self.items.last_mut().unwrap()
    }

    pub(crate) fn group(&mut self, items: impl IntoIterator<Item = Entry<C>>) {
        let mut divider = !self.items.is_empty();
        for (label, key, command) in items {
            self.push(tr(label), shortcut(key), command).divider = divider;
            divider = false;
        }
    }

    // Only the outer Some closes the menu. Escape dismisses without a command.
    pub(crate) fn key(&mut self, e: &KeyDownEvent) -> Option<Option<C>> {
        let key = e.keystroke.key.as_str();
        if e.is_held && !matches!(key, "up" | "down") {
            return None;
        }
        let plain = e.keystroke.modifiers == gpui::Modifiers::default();
        if plain
            && key == "enter"
            && let Some(i) = self.cursor
        {
            return Some(self.items[i].command.clone());
        }
        if let Some(item) = self
            .items
            .iter()
            .find(|item| item.command.is_some() && matches_label(e, &item.shortcut))
        {
            return item.command.clone().map(Some);
        }
        if !plain {
            return None;
        }
        match key {
            "escape" => return Some(None),
            "up" | "down" | "home" | "end" => {
                self.cursor = step(&self.items, self.cursor, key);
                if let Some(i) = self.cursor {
                    self.scroll.scroll_to_item(i);
                }
            }
            _ => (),
        }
        None
    }

    pub(crate) fn render<T: 'static>(
        &self,
        cx: &Context<T>,
        apply: fn(&mut T, Option<C>, &mut Window, &mut Context<T>),
    ) -> impl IntoElement + use<T, C> {
        let panel = self
            .panel("edit-menu", false, cx, apply)
            .on_mouse_down_out(cx.listener(move |v, _, w, cx| apply(v, None, w, cx)));
        div().absolute().child(
            deferred(
                anchored()
                    .position(self.position)
                    .snap_to_window_with_margin(MENU_MARGIN)
                    .child(Panel {
                        panel,
                        width: px(self.width),
                        scroll: self.scroll.clone(),
                    }),
            )
            .priority(4),
        )
    }

    /// The rows alone, for a menu that belongs to a button. Long labels wrap,
    /// since the pane may be narrower than they are.
    pub(crate) fn rows<T: 'static>(
        &self,
        cx: &Context<T>,
        apply: fn(&mut T, Option<C>, &mut Window, &mut Context<T>),
    ) -> Stateful<Div> {
        self.panel("toolbar-menu", true, cx, apply)
    }

    fn panel<T: 'static>(
        &self,
        id: &'static str,
        wrap: bool,
        cx: &Context<T>,
        apply: fn(&mut T, Option<C>, &mut Window, &mut Context<T>),
    ) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let mut panel = popup(cx).id(id).role(Role::Menu).occlude();
        for (i, item) in self.items.iter().enumerate() {
            let shortcut = match item.shortcut.as_ref() {
                "Delete" => tr("DELETE"),
                "Enter" => tr("ENTER"),
                key => tr(key),
            };
            let row = menu_row(
                item.label.clone(),
                shortcut.to_owned().into(),
                self.cursor == Some(i),
                item.command.is_some(),
                wrap,
                None,
                cx,
            )
            .id(("menu-command", i))
            .role(Role::MenuItem)
            .aria_label(item.label.clone())
            .when(item.danger, |s| s.text_color(rgb(ui.error)))
            .when(item.checked, |s| s.child(crate::icon!("check", 15.).ml_2()))
            .when_some(item.command.clone(), |s, action| {
                s.on_click(cx.listener(move |v, _, w, cx| apply(v, Some(action.clone()), w, cx)))
            });
            // The divider belongs to the following row, so keyboard and scroll
            // indexes always refer to commands, never to the separators.
            panel = panel.child(
                div()
                    .flex_none()
                    .when(item.divider, |s| {
                        s.child(div().h(px(1.)).my(px(4.)).mx_2().bg(rgb(ui.border)))
                    })
                    .child(row),
            );
        }
        panel
    }
}

impl<C> Item<C> {
    fn new(
        label: impl Into<SharedString>,
        shortcut: impl Into<SharedString>,
        command: Option<C>,
    ) -> Self {
        Self {
            label: label.into(),
            shortcut: shortcut.into(),
            command,
            divider: false,
            checked: false,
            danger: false,
        }
    }
}

/// Move to the next enabled row and wrap around at either end.
fn step<C>(items: &[Item<C>], cursor: Option<usize>, key: &str) -> Option<usize> {
    let n = items.len();
    let forward = matches!(key, "down" | "home");
    let start = match key {
        "down" => cursor.map_or(0, |i| i + 1),
        "up" => cursor.unwrap_or(0) + n - 1,
        "home" => 0,
        _ => n - 1,
    };
    (0..n)
        .map(|d| (start + if forward { d } else { n - d }) % n)
        .find(|&i| items[i].command.is_some())
}
