use super::{Buffer, Draft, Edit, Menu, Views, navigate::Mode};
use crate::{chat_view::TextEdit, i18n::msg, theme::Preferences};
use gpui::{
    Context, Div, Entity, KeyDownEvent, MouseButton, MouseDownEvent, Window, div, prelude::*,
};

#[derive(Clone, Copy)]
pub(super) enum Command {
    Edit(TextEdit),
    Prompt(Mode),
    Location(usize, usize),
    Save,
    Wrap,
}

impl Edit {
    pub(super) fn code_area(&self, code: &Entity<Draft>, cx: &Context<Views>) -> Div {
        // Draft handles the click first, keeping a selection or placing the caret.
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .on_mouse_down(MouseButton::Right, cx.listener(Views::open_edit_menu))
            .child(code.clone())
            .when_some(self.menu.as_ref(), |area, menu| {
                area.child(menu.render(cx, Views::edit_command))
            })
    }
}

impl Views {
    fn open_edit_menu(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        w.prevent_default();
        let utf8_path = self
            .file
            .as_deref()
            .and_then(|path| path.to_str())
            .is_some();
        let Some(edit) = self.editor_mut() else {
            return;
        };
        let Buffer::Code(code) = &edit.buffer else {
            return;
        };
        let draft = code.read(cx);
        if draft.canceling_composition() {
            return;
        }
        let selected = draft.has_selection();
        let wrapping = cx.global::<Preferences>().editor_wrap;
        let can_save = edit.saving.is_none() && edit.dirty(cx);
        let action = |enabled: bool, cmd| enabled.then_some(Command::Edit(cmd));
        edit.menu = Some(Menu::new(
            e.position,
            vec![
                ("Undo", "Ctrl+Z", action(draft.can_undo(), TextEdit::Undo)),
                (
                    "Redo",
                    "Ctrl+Shift+Z",
                    action(draft.can_redo(), TextEdit::Redo),
                ),
                ("Cut", "Ctrl+X", action(selected, TextEdit::Cut)),
                ("Copy", "Ctrl+C", action(selected, TextEdit::Copy)),
                (
                    "Copy path & line #",
                    "",
                    draft
                        .line_reference_at(e.position)
                        .filter(|_| utf8_path)
                        .map(|(first, last)| Command::Location(first, last)),
                ),
                ("Paste", "Ctrl+V", Some(Command::Edit(TextEdit::Paste))),
                (
                    "Select all",
                    "Ctrl+A",
                    action(!draft.text().is_empty(), TextEdit::SelectAll),
                ),
                ("Find", "Ctrl+F", Some(Command::Prompt(Mode::Find))),
                ("Go to line", "Ctrl+G", Some(Command::Prompt(Mode::Line))),
                ("Save", "Ctrl+S", can_save.then_some(Command::Save)),
                (
                    "Wrap lines",
                    if wrapping { "On" } else { "Off" },
                    Some(Command::Wrap),
                ),
            ],
        ));
        cx.notify();
    }

    pub(in crate::views) fn edit_menu_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(menu) = self.editor_mut().and_then(|edit| edit.menu.as_mut()) else {
            return false;
        };
        cx.stop_propagation();
        w.prevent_default();
        if let Some(command) = menu.key(event, cx) {
            self.edit_command(command, w, cx);
        } else {
            cx.notify();
        }
        true
    }

    pub(super) fn edit_command(
        &mut self,
        command: Option<Command>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = self.editor_mut() else {
            return;
        };
        edit.menu = None;
        cx.notify();
        if edit.composing(cx) {
            return;
        }
        match command {
            Some(Command::Edit(action)) => {
                if let Buffer::Code(code) = &edit.buffer {
                    code.update(cx, |draft, cx| {
                        draft.edit(action, w, cx);
                        w.notify_text_input_changed(&draft.focus);
                    });
                }
            }
            Some(Command::Location(first, last)) => {
                if let Some(path) = self.file.as_deref().and_then(|path| path.to_str()) {
                    let mut reference = format!("{path}#L{first}");
                    if first != last {
                        reference.push_str(&format!("-L{last}"));
                    }
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(reference));
                }
            }
            Some(Command::Prompt(mode)) => edit.open_prompt(mode, w, cx),
            Some(Command::Save) => self.save(cx),
            Some(Command::Wrap) => {
                let mut prefs = cx.global::<Preferences>().clone();
                prefs.editor_wrap = !prefs.editor_wrap;
                // Another window may have saved different settings since startup.
                let saved = Preferences::load().and_then(|mut disk| {
                    disk.editor_wrap = prefs.editor_wrap;
                    disk.save()
                });
                match saved {
                    Ok(()) => cx.set_global(prefs),
                    Err(e) => {
                        edit.error = Some(msg(
                            "Check write access to gladterm/settings.json. {}",
                            &[&e],
                        ));
                    }
                }
            }
            None => {}
        }
    }
}
