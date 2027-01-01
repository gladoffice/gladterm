//! An override belongs to the current editor. Changing it never edits the buffer.
use super::{Buffer, Draft, Edit, UiColors, Views};
use crate::speech::Spoken;
use crate::{
    i18n::tr,
    views::{browser::tool, data::syntax},
};
use gpui::{
    Context, Div, Entity, KeyDownEvent, MouseButton, ScrollStrategy, Subscription,
    UniformListScrollHandle, Window, div, prelude::*, px, relative, rgb, uniform_list,
};
use std::rc::Rc;

pub(super) struct Filter {
    pub(super) draft: Entity<Draft>,
    _observe: Subscription,
    matches: Rc<[Option<&'static str>]>,
    cursor: usize,
    scroll: UniformListScrollHandle,
}

fn label(name: Option<&'static str>) -> &'static str {
    match name {
        None => tr("Auto"),
        Some(syntax::PLAIN) => tr("Text"),
        Some("Bourne Again Shell (bash)") => "Bash",
        Some(name) => name,
    }
}

/// `auto`, `text` or the name of a language, ignoring case.
pub(super) fn named(input: &str) -> Option<Option<&'static str>> {
    if input.eq_ignore_ascii_case("auto") {
        return Some(None);
    }
    if input.eq_ignore_ascii_case("text") {
        return Some(Some(syntax::PLAIN));
    }
    let named = |name: &&'static str| {
        name.eq_ignore_ascii_case(input) || label(Some(name)).eq_ignore_ascii_case(input)
    };
    let mut names = syntax::languages().iter().copied();
    names.find(named).map(Some)
}

fn choices(input: &str) -> Vec<Option<&'static str>> {
    let query = input.trim().to_ascii_lowercase();
    let mut result: Vec<_> = [None, Some(syntax::PLAIN)]
        .into_iter()
        .chain(syntax::languages().iter().copied().map(Some))
        .collect();
    if !query.is_empty() {
        let matching = match syntax::detect(&query, "") {
            syntax::PLAIN if query.trim_start_matches('.') != "txt" => None,
            detected => Some(detected),
        };
        result.retain(|&name| {
            (name.is_some() && name == matching)
                || label(name).to_ascii_lowercase().contains(&query)
        });
        result.sort_by_key(|&name| {
            let text = label(name).to_ascii_lowercase();
            (text != query, name != matching, !text.starts_with(&query))
        });
    }
    result
}

impl Edit {
    fn open_language(&mut self, w: &mut Window, cx: &mut Context<Views>) {
        if self.composing(cx) {
            return;
        }
        let draft = cx.new(|cx| Draft::pane_field("Language", cx).localized());
        w.focus(&draft.read(cx).focus.clone(), cx);
        self.encoding_open = false;
        self.language_filter = Some(Filter {
            _observe: cx.observe(&draft, |v, input, cx| {
                if let Some(filter) = v.editor_mut().and_then(|e| e.language_filter.as_mut()) {
                    filter.matches = choices(input.read(cx).text()).into();
                    filter.cursor = 0;
                    filter.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            }),
            draft,
            matches: choices("").into(),
            cursor: 0,
            scroll: UniformListScrollHandle::default(),
        });
        cx.notify();
    }

    fn choose_language(
        &mut self,
        language: Option<&'static str>,
        w: &mut Window,
        cx: &mut Context<Views>,
    ) {
        if let Buffer::Code(code) = &self.buffer {
            code.update(cx, |draft, cx| draft.set_code_language(language, cx));
            w.focus(&code.read(cx).focus.clone(), cx);
        }
        self.language_filter = None;
        cx.notify();
    }

    pub(super) fn language_button(&self, bar: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let Buffer::Code(code) = &self.buffer else {
            return bar;
        };
        let (manual, active) = code.read(cx).code_language();
        let name = div()
            .truncate()
            .child(label(Some(manual.unwrap_or(active))));
        let open = self.language_filter.is_some();
        let button = tool("Syntax highlighting", name, ui)
            .w_auto()
            .flex_shrink_1()
            .min_w_0()
            .max_w(px(112.))
            .px_1()
            .aria_expanded(open)
            .when(open, |button| button.bg(rgb(ui.selected)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        bar.child(crate::button::opener(
            button,
            open,
            Self::listener(cx, move |edit, _, w, cx| {
                if !open {
                    edit.open_language(w, cx);
                }
            }),
        ))
    }

    pub(super) fn language_picker(&self, pane: Div, ui: UiColors, cx: &Context<Views>) -> Div {
        let Buffer::Code(code) = &self.buffer else {
            return pane;
        };
        let pane = pane.capture_key_down(Self::listener(cx, |edit, e: &KeyDownEvent, w, cx| {
            let keys = &e.keystroke;
            if keys.key == "y"
                && keys.modifiers == (gpui::Modifiers::secondary_key(cx) | gpui::Modifiers::shift())
            {
                cx.stop_propagation();
                edit.open_language(w, cx);
            }
        }));
        let Some(filter) = &self.language_filter else {
            return pane;
        };
        let (manual, _) = code.read(cx).code_language();
        let matches = filter.matches.clone();
        let cursor = filter.cursor;
        let popup = crate::context_menu::popup(cx)
            .id("editor-language")
            .absolute()
            .bottom(px(cx.global::<crate::theme::Preferences>().bar_height()))
            .right_1()
            .w(px(236.))
            .max_w_full()
            .max_h(relative(0.75))
            .occlude()
            .on_mouse_down_out(cx.listener(|v, _, w, cx| {
                if crate::tabs::input_menu::active(w, cx) {
                    return;
                }
                let Some(edit) = v.editor_mut() else { return };
                edit.language_filter = None;
                w.focus(&v.editor_focus, cx);
                cx.notify();
            }))
            .capture_key_down(Self::listener(cx, |edit, e: &KeyDownEvent, w, cx| {
                let Some(filter) = &mut edit.language_filter else {
                    return;
                };
                if e.prefer_character_input || filter.draft.read(cx).canceling_composition() {
                    return;
                }
                let count = filter.matches.len();
                match e.keystroke.key.as_str() {
                    "up" if count > 0 => filter.cursor = (filter.cursor + count - 1) % count,
                    "down" if count > 0 => filter.cursor = (filter.cursor + 1) % count,
                    "enter" if count > 0 => {
                        let language = filter.matches[filter.cursor];
                        cx.stop_propagation();
                        return edit.choose_language(language, w, cx);
                    }
                    _ => return,
                }
                filter
                    .scroll
                    .scroll_to_item(filter.cursor, ScrollStrategy::Nearest);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(div().flex_none().child(filter.draft.clone()));
        if matches.is_empty() {
            return pane.child(
                popup.child(
                    div()
                        .p_2()
                        .child(crate::speech::news(tr("No matches. Try a shorter search."))),
                ),
            );
        }
        let row = px(27.).max(crate::theme::ui_text(cx) * 1.65);
        let height = row * matches.len().min(9) as f32;
        let count = matches.len();
        let list = uniform_list(
            "language-choices",
            matches.len(),
            cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|index| {
                        let language = matches[index];
                        div()
                            .id(("language", index))
                            .role(gpui::Role::ListBoxOption)
                            .aria_label(label(language))
                            .aria_selected(index == cursor)
                            .aria_position_in_set(index)
                            .said_when(index == cursor, label(language))
                            .h(row)
                            .px_2()
                            .flex()
                            .items_center()
                            .rounded_md()
                            .cursor_pointer()
                            .when(index == cursor, |row| row.bg(rgb(ui.selected)))
                            .hover(move |row| row.bg(rgb(ui.hover)))
                            .child(div().flex_1().truncate().child(label(language)))
                            .when(language == manual, |r| r.child(crate::icon!("check", 15.)))
                            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                            .on_click(Self::listener(cx, move |edit, _, w, cx| {
                                edit.choose_language(language, w, cx);
                            }))
                    })
                    .collect()
            }),
        )
        .track_scroll(&filter.scroll)
        .min_h_0()
        .h(height);
        pane.child(
            popup
                .child(crate::speech::list(tr("Language"), count, list))
                .children(crate::scrollbar::vertical(&filter.scroll, cx)),
        )
    }
}

#[test]
fn filtering_by_name_or_extension_promotes_the_exact_language() {
    assert_eq!(choices("Rust").first(), Some(&Some("Rust")));
    assert_eq!(choices(".exs").first(), Some(&Some("Elixir")));
    assert_eq!(choices("TSX").first(), Some(&Some("TypeScriptReact")));
}
