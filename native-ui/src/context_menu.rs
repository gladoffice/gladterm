//! Clipboard commands use the same editor and PTY paths as keyboard shortcuts.
//! Keep the selected text at right click, since output can stream under the menu.
use crate::{Client, Mode, reader::TextEdit};
use gpui::{
    ClipboardItem, Context, EntityInputHandler, MouseButton, MouseDownEvent, Pixels, Point, Window,
    anchored, deferred, div, prelude::*, px, rgb,
};

enum Target {
    Document(String),
    Draft,
    Grid(Option<String>),
}
pub(crate) struct Menu {
    position: Point<Pixels>,
    target: Target,
}
#[derive(Clone, Copy)]
enum Command {
    Copy,
    Quote,
    Paste,
    Edit(TextEdit),
}

impl Client {
    fn open_menu(
        &mut self,
        target: Target,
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
            target,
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
        self.open_menu(Target::Grid(selected), e, w, cx)
    }

    pub(crate) fn draft_menu(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_menu(Target::Draft, e, w, cx)
    }

    pub(crate) fn document_menu(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.reader.selection_text();
        if !text.is_empty() {
            self.open_menu(Target::Document(text), e, w, cx);
        }
    }

    fn menu_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        cx.notify();
        match (menu.target, command) {
            (Target::Document(text) | Target::Grid(Some(text)), Command::Copy) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status("Copied selected text.", cx);
            }
            (Target::Document(text), Command::Quote) => {
                if let Err(e) = self.reader.insert_quote(&text, window, cx) {
                    self.status(e, cx);
                }
            }
            (Target::Grid(_), Command::Paste) => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.paste(item, window, cx);
                }
            }
            (Target::Draft, Command::Edit(action)) if !self.composing(cx) => {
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
    pub(crate) fn render(&self, client: &Client, cx: &Context<Client>) -> impl IntoElement + use<> {
        let mut panel = div()
            .id("edit-menu")
            .occlude()
            .flex()
            .flex_col()
            .w(px(196.))
            .p_1()
            .rounded_lg()
            .shadow_lg()
            .border_1()
            .border_color(rgb(0x40516a))
            .bg(rgb(0x1b2737))
            .on_mouse_down_out(cx.listener(|c, _, _, cx| {
                c.menu = None;
                cx.notify();
            }));
        let item =
            |name: &'static str, key: &'static str, enabled, command| {
                div()
                    .id(name)
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px_3()
                    .rounded_md()
                    .text_size(px(14.))
                    .text_color(rgb(if enabled { 0xe5edfa } else { 0x76869a }))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .when(enabled, |row| {
                        row.cursor_pointer()
                            .hover(|s| s.bg(rgb(0x324760)))
                            .on_click(cx.listener(move |c, _, window, cx| {
                                c.menu_command(command, window, cx)
                            }))
                    })
                    .child(name)
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(0x9aafca))
                            .child(key),
                    )
            };
        panel = match &self.target {
            Target::Document(_) => panel
                .child(item("Copy", "Ctrl+C", true, Command::Copy))
                .when(client.reader.editable_text(cx).is_ok(), |s| {
                    s.child(item("Quote", "", true, Command::Quote))
                }),
            Target::Grid(text) => panel
                .child(item("Copy", "Ctrl+Shift+C", text.is_some(), Command::Copy))
                .when(
                    !client.view.watching() && matches!(client.mode, Mode::Terminal),
                    |s| s.child(item("Paste", "Ctrl+Shift+V", true, Command::Paste)),
                ),
            Target::Draft => {
                let draft = client.reader.editor.read(cx);
                let selected = draft.has_selection();
                panel
                    .child(item(
                        "Cut",
                        "Ctrl+X",
                        selected,
                        Command::Edit(TextEdit::Cut),
                    ))
                    .child(item(
                        "Copy",
                        "Ctrl+C",
                        selected,
                        Command::Edit(TextEdit::Copy),
                    ))
                    .child(item(
                        "Paste",
                        "Ctrl+V",
                        true,
                        Command::Edit(TextEdit::Paste),
                    ))
                    .child(item(
                        "Select all",
                        "Ctrl+A",
                        !draft.text().is_empty(),
                        Command::Edit(TextEdit::SelectAll),
                    ))
            }
        };
        deferred(
            anchored()
                .position(self.position)
                .snap_to_window_with_margin(px(6.))
                .child(panel),
        )
        .priority(2)
    }
}
