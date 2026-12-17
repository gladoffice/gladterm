use super::{Buffer, Draft, Edit, UiColors, Views};
use crate::{
    chat_view::TextEdit,
    i18n::{msg, tr},
    views::{browser::tool, strip},
};
use gpui::{
    Context, Div, Entity, KeyDownEvent, Modifiers, MouseButton, Window, div, prelude::*, px, rgb,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Find,
    Line,
}

struct Prompt {
    mode: Mode,
    input: Entity<Draft>,
    error: Option<String>,
}

#[derive(Default)]
pub(super) struct Navigation {
    prompt: Option<Prompt>,
    last_find: String,
}

impl Edit {
    pub(super) fn navigation_buttons(&self, bar: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let Buffer::Code(code) = &self.buffer else {
            return bar;
        };
        let (line, column) = code.read(cx).line_column();
        let position = div().child(msg("Ln {}, Col {}", &[&line, &column]));
        let search = div().child(
            crate::icons::search()
                .size(px(15.))
                .text_color(rgb(ui.text)),
        );
        bar.child(
            tool("Go to line", position, ui)
                .w_auto()
                .px_1()
                .on_click(Self::listener(cx, |edit, _, w, cx| {
                    edit.open_prompt(Mode::Line, w, cx)
                })),
        )
        .child(
            tool("Find", search, ui).on_click(Self::listener(cx, |edit, _, w, cx| {
                edit.open_prompt(Mode::Find, w, cx)
            })),
        )
    }

    pub(super) fn navigation_body(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let pane = pane.capture_key_down(Self::listener(cx, Self::navigation_key));
        let Some(prompt) = &self.navigation.prompt else {
            return pane;
        };
        let mut bar = strip(ui, cx)
            .id("editor-query")
            .h(px(46.))
            .border_b_1()
            .child(match prompt.mode {
                Mode::Line => tr("Go to line"),
                Mode::Find => tr("Find"),
            })
            .child(div().min_w_0().flex_1().child(prompt.input.clone()));
        let submit = |label, icon, previous| {
            tool(label, icon, ui)
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(Self::listener(cx, move |edit, _, w, cx| {
                    edit.submit_prompt(previous, w, cx)
                }))
        };
        bar = match prompt.mode {
            Mode::Line => bar.child(submit(
                "Go to line",
                crate::icon!("corner-down-left", 15.),
                false,
            )),
            Mode::Find => bar
                .child(submit("Find previous", crate::icon!("arrow-up", 15.), true))
                .child(submit("Find next", crate::icon!("arrow-down", 15.), false)),
        };
        pane.child(
            bar.child(
                tool("Close", crate::icon!("x", 15.), ui)
                    .on_click(Self::listener(cx, |edit, _, w, cx| {
                        edit.close_prompt(w, cx)
                    })),
            ),
        )
        .when_some(prompt.error.as_ref(), |p, error| {
            p.child(div().px_2().text_color(rgb(ui.error)).child(error.clone()))
        })
    }

    fn navigation_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Views>) {
        let k = &e.keystroke;
        let mods = k.modifiers;
        let prompt = self.navigation.prompt.as_ref();
        if self.composing(cx) || prompt.is_some_and(|p| p.input.read(cx).canceling_composition()) {
            return;
        }
        let plain = mods == Modifiers::default();
        match k.key.as_str() {
            "g" if mods == Modifiers::secondary_key(cx) => self.open_prompt(Mode::Line, w, cx),
            "f" if mods == Modifiers::secondary_key(cx) => self.open_prompt(Mode::Find, w, cx),
            "escape" if plain && prompt.is_some() => self.close_prompt(w, cx),
            "enter" if prompt.is_some_and(|p| p.input.read(cx).focus.is_focused(w)) => {
                self.submit_prompt(mods.shift, w, cx)
            }
            "f3" if plain || mods == Modifiers::shift() => {
                if prompt.is_none_or(|p| p.mode != Mode::Find) {
                    self.open_prompt(Mode::Find, w, cx);
                }
                self.submit_prompt(mods.shift, w, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn open_prompt(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Views>) {
        let Buffer::Code(code) = &self.buffer else {
            return;
        };
        let code = code.read(cx);
        if code.canceling_composition() {
            return;
        }
        let selected = code.selected();
        let initial = match mode {
            Mode::Line => code.line_column().0.to_string(),
            Mode::Find if !selected.is_empty() && !selected.contains(['\n', '\r']) => {
                selected.to_owned()
            }
            Mode::Find => self.navigation.last_find.clone(),
        };
        let input = cx.new(|cx| {
            let mut field = Draft::new(cx);
            field.single_line = true;
            field.set_text(initial, cx);
            field
        });
        w.focus(&input.read(cx).focus.clone(), cx);
        input.update(cx, |field, cx| field.edit(TextEdit::SelectAll, w, cx));
        self.navigation.prompt = Some(Prompt {
            mode,
            input,
            error: None,
        });
        cx.notify();
    }

    fn close_prompt(&mut self, w: &mut Window, cx: &mut Context<Views>) {
        self.navigation.prompt = None;
        if let Buffer::Code(code) = &self.buffer {
            w.focus(&code.read(cx).focus.clone(), cx);
        }
        cx.notify();
    }

    fn submit_prompt(&mut self, previous: bool, w: &mut Window, cx: &mut Context<Views>) {
        let Buffer::Code(code) = &self.buffer else {
            return;
        };
        let Some(prompt) = &mut self.navigation.prompt else {
            return;
        };
        let field = prompt.input.read(cx);
        if field.canceling_composition() || code.read(cx).canceling_composition() {
            return;
        }
        let query = field.text().to_owned();
        match prompt.mode {
            Mode::Line => {
                if let Ok(line) = query.trim().parse()
                    && code.update(cx, |draft, cx| draft.go_to_line(line, w, cx))
                {
                    return self.close_prompt(w, cx);
                }
                let lines = code.read(cx).text().matches('\n').count() + 1;
                prompt.error = Some(msg("Enter a line number from 1 to {}.", &[&lines]));
            }
            Mode::Find if query.is_empty() => return,
            Mode::Find => {
                let found = code.update(cx, |draft, cx| draft.find_text(&query, previous, w, cx));
                self.navigation.last_find = query;
                prompt.error = (!found).then(|| tr("No matches. Try a shorter search.").into());
            }
        }
        cx.notify();
    }
}
