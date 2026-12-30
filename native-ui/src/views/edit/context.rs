use super::{Buffer, Draft, Edit, Menu, Views, navigate::Mode};
use crate::{
    chat_view::{Folding, TextEdit},
    context_menu::matches_shortcut,
    i18n::{shortcut, tr},
    tabs::Tabs,
    theme::Preferences,
    views::Related,
};
use gladterm_control::Action;
use gpui::{
    App, Context, Div, Entity, KeyDownEvent, MouseButton, MouseDownEvent, Window, div, prelude::*,
};

const COPY_LOCATION: &str = "Ctrl+Shift+C";
const NEXT: &str = "Ctrl+D";
const ALL: &str = "Ctrl+Shift+L";
const WRAP: &str = "Alt+Z";

#[derive(Clone, Copy)]
pub(super) enum Command {
    Edit(TextEdit),
    Prompt(Mode),
    Occurrence { all: bool },
    Location(usize, usize),
    Related,
    Save,
    Wrap,
    Fold(Folding),
}

/// Wrap long lines in all Editors.
pub(super) fn set_wrap(
    wrap: bool,
    cx: &mut App,
) -> impl Future<Output = Result<(), String>> + use<> {
    let mut prefs = cx.global::<Preferences>().clone();
    prefs.editor_wrap = wrap;
    cx.set_global(prefs);
    crate::views::preferences::change(cx, move |prefs| prefs.editor_wrap = wrap)
}

impl Edit {
    pub(super) fn code_area(&self, code: &Entity<Draft>, cx: &Context<Views>) -> Div {
        code.read(cx).menu.set(self.menu.is_some());
        // Draft handles the click first, keeping a selection or placing the caret.
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .on_mouse_down(MouseButton::Right, cx.listener(Views::open_edit_menu))
            .child(code.clone())
            .when_some(self.menu.as_ref(), |area, menu| {
                area.child(menu.render_focused(Some(&code.read(cx).focus), cx, Views::edit_command))
            })
    }
}

impl Views {
    fn open_edit_menu(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        w.prevent_default();
        let named = self.file.is_some();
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
        let has_text = !draft.file().is_empty();
        let wrapping = cx.global::<Preferences>().editor_wrap;
        let can_save = !edit.document.saving.get() && edit.dirty(cx);
        let action = |enabled: bool, cmd| enabled.then_some(Command::Edit(cmd));
        let folded = draft.folds() > 0;
        let keys = w.root::<Tabs>().flatten();
        let mut folding = Menu::new(e.position, vec![]);
        for spec in Action::ALL {
            let Some(what) = Folding::from_action(spec.action) else {
                continue;
            };
            let enabled = match what {
                Folding::Unfold(_) | Folding::UnfoldAll => folded,
                _ => has_text,
            };
            let key = keys.as_ref().map(|t| t.read(cx).key_label(spec.action));
            folding.push(
                tr(spec.title),
                key.unwrap_or_default(),
                enabled.then_some(Command::Fold(what)),
            );
        }
        let mut menu = Menu::wide(e.position);
        menu.group([
            ("Undo", "Ctrl+Z", action(draft.can_undo(), TextEdit::Undo)),
            (
                "Redo",
                "Ctrl+Shift+Z",
                action(draft.can_redo(), TextEdit::Redo),
            ),
        ]);
        menu.group([
            ("Cut", "Ctrl+X", action(has_text, TextEdit::Cut)),
            ("Copy", "Ctrl+C", action(has_text, TextEdit::Copy)),
            ("Paste", "Ctrl+V", Some(Command::Edit(TextEdit::Paste))),
            (
                "Select all",
                "Ctrl+A",
                action(has_text, TextEdit::SelectAll),
            ),
        ]);
        menu.group([
            (
                "Copy path & line #",
                COPY_LOCATION,
                draft
                    .line_reference_at(e.position)
                    .filter(|_| utf8_path && edit.document.original.borrow().page.is_none())
                    .map(|(first, last)| Command::Location(first, last)),
            ),
            ("Find", "Ctrl+F", Some(Command::Prompt(Mode::Find))),
            ("Go to line", "Ctrl+G", Some(Command::Prompt(Mode::Line))),
            ("Replace", "Ctrl+H", Some(Command::Prompt(Mode::Replace))),
            (
                Related::LABEL,
                Related::SHORTCUT,
                named.then_some(Command::Related),
            ),
            (
                "Select next occurrence",
                NEXT,
                has_text.then_some(Command::Occurrence { all: false }),
            ),
            (
                "Select all occurrences",
                ALL,
                has_text.then_some(Command::Occurrence { all: true }),
            ),
        ]);
        menu.group([("Save", "Ctrl+S", can_save.then_some(Command::Save))]);
        menu.push(tr("Wrap lines"), shortcut(WRAP), Some(Command::Wrap))
            .checked = wrapping;
        menu.submenu(tr("Folding"), folding);
        edit.menu = Some(menu);
        cx.notify();
    }

    pub(in crate::views) fn edit_menu_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(edit) = self.editor_mut() else {
            return false;
        };
        let Some(menu) = edit.menu.as_mut() else {
            let Buffer::Code(code) = &edit.buffer else {
                return false;
            };
            let draft = code.read(cx);
            if !draft.focus.is_focused(w)
                || draft.canceling_composition()
                || crate::platform::input::types_character(event, cx)
            {
                return false;
            }
            let command = if matches_shortcut(event, COPY_LOCATION) {
                if edit.document.original.borrow().page.is_some() {
                    w.prevent_default();
                    cx.stop_propagation();
                    return true;
                }
                let (first, last) = draft.caret_line_reference();
                Command::Location(first, last)
            } else if matches_shortcut(event, Related::SHORTCUT) {
                Command::Related
            } else if matches_shortcut(event, NEXT) {
                Command::Occurrence { all: false }
            } else if matches_shortcut(event, ALL) {
                Command::Occurrence { all: true }
            } else if matches_shortcut(event, WRAP) {
                Command::Wrap
            } else {
                return false;
            };
            w.prevent_default();
            cx.stop_propagation();
            if !event.is_held {
                self.edit_command(Some(command), w, cx);
            }
            return true;
        };
        cx.stop_propagation();
        w.prevent_default();
        if let Some(command) = menu.key(event) {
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
            Some(Command::Occurrence { all }) => edit.occurrence(all, w, cx),
            Some(Command::Related) => {
                if let Some(path) = self.file() {
                    cx.emit(Related(path.to_owned()));
                }
            }
            Some(Command::Save) => self.save(w, cx),
            Some(Command::Wrap) => {
                let wrap = !cx.global::<Preferences>().editor_wrap;
                let save = set_wrap(wrap, cx);
                let focus = self.editor_focus.clone();
                cx.spawn(async move |this, cx| {
                    if let Err(error) = save.await {
                        let _ = this.update(cx, |v, cx| {
                            if let Some(edit) = v.edit_for_focus(&focus) {
                                edit.error = Some(error);
                                cx.notify();
                            }
                        });
                    }
                })
                .detach();
            }
            Some(Command::Fold(what)) => {
                if let Buffer::Code(code) = &edit.buffer {
                    code.update(cx, |draft, cx| draft.fold(what, w, cx));
                }
            }
            None => {}
        }
    }

    /// Whether this Editor shows text that can fold.
    pub(crate) fn can_fold(&self) -> bool {
        !self.show_preview
            && self
                .current_edit()
                .is_some_and(|edit| matches!(edit.buffer, Buffer::Code(_)))
    }

    /// Run an action of the group Editor.
    pub(crate) fn run_fold(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        let what = Folding::from_action(action).map(Command::Fold);
        self.edit_command(what, w, cx);
    }

    /// The same for a key. The text needs the focus and no open menu.
    pub(crate) fn fold_key(
        &mut self,
        action: Action,
        held: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(edit) = self.current_edit().filter(|_| self.can_fold()) else {
            return false;
        };
        let Buffer::Code(code) = &edit.buffer else {
            return false;
        };
        if edit.menu.is_some() || !code.read(cx).focus.is_focused(w) || edit.composing(cx) {
            return false;
        }
        if !held {
            self.run_fold(action, w, cx);
        }
        true
    }
}
