//! Clipboard commands use the same editor and PTY paths as keyboard shortcuts.
//! Keep the selected text at right click, since output can stream under the menu.
use crate::{Client, Mode, i18n::tr, reader::TextEdit, theme::Theme};
use gpui::{
    App, ClipboardItem, Context, Div, EntityInputHandler, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Point, Stateful, Window, anchored, deferred, div, prelude::*, px, rgb,
};

pub fn popup(cx: &App) -> Div {
    let base = Theme::get(cx).toolbar;
    div()
        .flex()
        .flex_col()
        .p_1()
        .rounded_lg()
        .shadow_lg()
        .border_1()
        .border_color(rgb(0x40516a))
        .bg(rgb(base.0))
        .text_size(px(14.))
        .text_color(rgb(base.ink(0xe5edfa)))
}

pub fn row(
    label: &'static str,
    key: impl Into<gpui::SharedString>,
    selected: bool,
    enabled: bool,
    harness: Option<crate::chat::Harness>,
    cx: &App,
) -> Stateful<Div> {
    let theme = Theme::get(cx);
    let focus = theme.toolbar.mix(theme.accent, 24);
    div()
        .id(label)
        .flex()
        .items_center()
        .justify_between()
        .h(px(32.))
        .px_3()
        .rounded_md()
        .when(selected, |s| {
            s.bg(rgb(focus.0)).text_color(rgb(focus.ink(0xffffff)))
        })
        .when(enabled, |s| {
            s.cursor_pointer()
                .hover(move |s| s.bg(rgb(focus.0)).text_color(rgb(focus.ink(0xffffff))))
        })
        .when(!enabled, |s| s.opacity(0.52))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .when_some(harness, |s, h| s.child(h.mark(17.).mr_2()))
        .child(div().min_w_0().flex_1().truncate().child(tr(label)))
        .child(div().text_size(px(12.)).opacity(0.78).child(key.into()))
}

#[derive(Clone, Copy)]
enum Command {
    Copy,
    Quote,
    Paste,
    Edit(TextEdit),
}

type Entry = (&'static str, &'static str, Option<Command>);

pub(crate) struct Menu {
    position: Point<Pixels>,
    selection: String,
    items: Vec<Entry>,
    cursor: Option<usize>,
}

impl Client {
    fn open_menu(
        &mut self,
        selection: String,
        items: Vec<Entry>,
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
            position: event.position,
            selection,
            items,
            cursor: None,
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
        let draft = self.reader.editor.read(cx);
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
        let text = self.reader.selection_text();
        if !text.is_empty() {
            let mut items = vec![("Copy", "Ctrl+C", Some(Command::Copy))];
            if self.reader.editable_text(cx).is_ok() {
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
        let key = e.keystroke.key.as_str();
        let command = gpui::Modifiers::secondary_key(cx);
        let modifiers = e.keystroke.modifiers;
        if modifiers == command || modifiers == command | gpui::Modifiers::shift() {
            let prefix = if modifiers.shift {
                "Ctrl+Shift+"
            } else {
                "Ctrl+"
            };
            if let Some(i) = menu.items.iter().position(|(_, shortcut, action)| {
                action.is_some()
                    && shortcut
                        .strip_prefix(prefix)
                        .is_some_and(|k| k.eq_ignore_ascii_case(key))
            }) {
                self.menu_command(i, w, cx);
            }
            return;
        }
        let n = menu.items.len();
        match key {
            "escape" => self.menu = None,
            "up" | "down" | "home" | "end" => {
                let forward = matches!(key, "down" | "home");
                let start = match key {
                    "down" => menu.cursor.map_or(0, |i| i + 1),
                    "up" => menu.cursor.unwrap_or(0) + n - 1,
                    "home" => 0,
                    _ => n - 1,
                };
                menu.cursor = (0..n)
                    .map(|d| (start + if forward { d } else { n - d }) % n)
                    .find(|&i| menu.items[i].2.is_some());
            }
            "enter" if !e.is_held => {
                if let Some(i) = menu.cursor {
                    self.menu_command(i, w, cx);
                }
                return;
            }
            _ => return,
        }
        cx.notify();
    }

    fn menu_command(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        cx.notify();
        match menu.items[index].2 {
            Some(Command::Copy) => {
                cx.write_to_clipboard(ClipboardItem::new_string(menu.selection));
                self.status("Copied selected text.", cx);
            }
            Some(Command::Quote) => {
                if let Err(e) = self.reader.insert_quote(&menu.selection, window, cx) {
                    self.status(e, cx);
                }
            }
            Some(Command::Paste) => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.paste(item, window, cx);
                }
            }
            Some(Command::Edit(action)) if !self.composing(cx) => {
                self.reader.editor.update(cx, |draft, cx| {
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
        let mut panel = popup(cx)
            .id("edit-menu")
            .occlude()
            .w(px(208.))
            .on_mouse_down_out(cx.listener(|c, _, _, cx| {
                c.menu = None;
                cx.notify();
            }));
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
                .when(command.is_some(), |s| {
                    s.on_click(cx.listener(move |c, _, w, cx| c.menu_command(i, w, cx)))
                }),
            );
        }
        deferred(
            anchored()
                .position(self.position)
                .snap_to_window_with_margin(px(6.))
                .child(panel),
        )
        .priority(2)
    }
}
