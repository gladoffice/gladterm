//! Clipboard commands use the same editor and PTY paths as keyboard shortcuts.
//! Keep the selected text at right click, since output can stream under the menu.
use crate::{
    Client, Mode,
    chat_view::TextEdit,
    i18n::tr,
    theme::{Color, Theme},
};
use gpui::{
    App, ClipboardItem, Context, Div, EntityInputHandler, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Point, Stateful, Window, anchored, deferred, div, prelude::*, px, rgb,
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
        .text_size(crate::theme::ui_text(cx, 14.))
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
    let ui = Theme::get(cx).ui();
    div()
        .id(label)
        .flex()
        .items_center()
        .justify_between()
        .h(px(32.))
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
        .when_some(harness, |s, h| s.child(h.mark(17.).mr_2()))
        .child(div().min_w_0().flex_1().truncate().child(tr(label)))
        .child(
            div()
                .text_size(crate::theme::ui_text(cx, 12.))
                .opacity(0.78)
                .child(key.into()),
        )
}

#[derive(Clone, Copy)]
enum Command {
    Copy,
    Quote,
    Paste,
    Edit(TextEdit),
}

type Entry<C> = (&'static str, &'static str, Option<C>);

pub(crate) struct Menu {
    selection: String,
    actions: Actions<Command>,
}

pub(crate) struct Actions<C> {
    position: Point<Pixels>,
    items: Vec<Entry<C>>,
    cursor: Option<usize>,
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
        if !self.view.watching() && matches!(self.mode, Mode::Terminal) {
            items.push(("Paste", "Ctrl+Shift+V", Some(Command::Paste)));
        }
        self.open_menu(selected.unwrap_or_default(), items, e, w, cx);
    }

    pub(crate) fn draft_menu(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft = self.conversation.editor.read(cx);
        let selected = draft.has_selection();
        let items = vec![
            (
                "Cut",
                "Ctrl+X",
                selected.then_some(Command::Edit(TextEdit::Cut)),
            ),
            (
                "Copy",
                "Ctrl+C",
                selected.then_some(Command::Edit(TextEdit::Copy)),
            ),
            ("Paste", "Ctrl+V", Some(Command::Edit(TextEdit::Paste))),
            (
                "Select all",
                "Ctrl+A",
                (!draft.text().is_empty()).then_some(Command::Edit(TextEdit::SelectAll)),
            ),
        ];
        self.open_menu(String::new(), items, e, w, cx)
    }

    pub(crate) fn document_menu(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.conversation.selection_text();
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
        if let Some(action) = menu.actions.key(e, cx) {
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
            Some(Command::Edit(action)) if !self.composing(cx) => {
                self.conversation.editor.update(cx, |draft, cx| {
                    window.focus(&draft.focus, cx);
                    draft.edit(action, window, cx);
                    window.notify_text_input_changed(&draft.focus);
                });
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

impl<C: Copy + 'static> Actions<C> {
    pub(crate) fn new(position: Point<Pixels>, items: Vec<Entry<C>>) -> Self {
        Self {
            position,
            items,
            cursor: None,
        }
    }

    // Only the outer Some closes the menu. Escape dismisses without a command.
    pub(crate) fn key(&mut self, e: &KeyDownEvent, cx: &App) -> Option<Option<C>> {
        let key = e.keystroke.key.as_str();
        let command = gpui::Modifiers::secondary_key(cx);
        let modifiers = e.keystroke.modifiers;
        if modifiers == command || modifiers == command | gpui::Modifiers::shift() {
            let prefix = if modifiers.shift {
                "Ctrl+Shift+"
            } else {
                "Ctrl+"
            };
            if let Some(i) = self.items.iter().position(|(_, shortcut, action)| {
                action.is_some()
                    && shortcut
                        .strip_prefix(prefix)
                        .is_some_and(|k| k.eq_ignore_ascii_case(key))
            }) {
                return Some(self.items[i].2);
            }
            return None;
        }
        let n = self.items.len();
        match key {
            "escape" => return Some(None),
            "up" | "down" | "home" | "end" => {
                let forward = matches!(key, "down" | "home");
                let start = match key {
                    "down" => self.cursor.map_or(0, |i| i + 1),
                    "up" => self.cursor.unwrap_or(0) + n - 1,
                    "home" => 0,
                    _ => n - 1,
                };
                self.cursor = (0..n)
                    .map(|d| (start + if forward { d } else { n - d }) % n)
                    .find(|&i| self.items[i].2.is_some());
            }
            "enter" if !e.is_held => {
                if let Some(i) = self.cursor {
                    return Some(self.items[i].2);
                }
                return None;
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
        let mut panel = popup(cx)
            .id("edit-menu")
            .occlude()
            .w(px(250.))
            .max_h(px(420.))
            .overflow_y_scroll()
            .on_mouse_down_out(cx.listener(move |v, _, w, cx| apply(v, None, w, cx)));
        for (i, &(label, shortcut, command)) in self.items.iter().enumerate() {
            panel = panel.child(
                row(
                    label,
                    tr(shortcut),
                    self.cursor == Some(i),
                    command.is_some(),
                    None,
                    cx,
                )
                .flex_none()
                .when_some(command, |s, action| {
                    s.on_click(cx.listener(move |v, _, w, cx| apply(v, Some(action), w, cx)))
                }),
            );
        }
        deferred(
            anchored()
                .position(self.position)
                .snap_to_window_with_margin(px(6.))
                .child(crate::scrollbar::Panel(panel)),
        )
        .priority(2)
    }
}
