//! Choose the sessions to search. Every check applies at once.
use super::*;
use crate::{
    context_menu::{self, matches_shortcut},
    i18n::shortcut,
    theme::{Theme, ui_text},
};
use gpui::{ScrollHandle, anchored, deferred};

pub(super) struct Picker {
    /// Row 0 is All. Sessions follow in the order of their tabs.
    cursor: usize,
    scroll: ScrollHandle,
}

impl Find {
    fn open_picker(&mut self, open: bool, cx: &mut Context<SearchWindow>) {
        if self.input.read(cx).composing() {
            return;
        }
        self.picker = open.then(|| Picker {
            cursor: 0,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
    }

    /// Without a session this checks all of them, or none if all are checked.
    fn check(&mut self, id: Option<&Id>, cx: &mut Context<SearchWindow>) {
        if self.input.read(cx).composing() {
            return;
        }
        let before = self.checked();
        if let Some(id) = id {
            if let Some(source) = self.sources.iter_mut().find(|s| s.id == *id) {
                source.checked ^= true;
            }
        } else {
            let checked = !self.all_checked();
            for source in &mut self.sources {
                source.checked = checked;
            }
        }
        self.every = self.all_checked();
        self.recheck(&before, cx);
    }

    /// Ctrl+Shift+F in a terminal that is not searched yet.
    pub(in crate::tabs) fn search_current(&mut self, cx: &mut Context<SearchWindow>) {
        if self.sources.iter().any(|s| s.current && !s.checked) {
            let before = self.checked();
            for source in &mut self.sources {
                source.checked = source.current;
            }
            self.every = false;
            self.recheck(&before, cx);
        }
    }

    pub(super) fn picker_key(&mut self, e: &KeyDownEvent, cx: &mut Context<SearchWindow>) -> bool {
        if self.sources.is_empty() {
            return false;
        }
        let k = &e.keystroke;
        let key = k.key.as_str();
        let all = matches_shortcut(e, "Alt+A");
        if all || matches_shortcut(e, "Alt+Down") {
            match all {
                _ if e.is_held => {}
                true => self.check(None, cx),
                false => self.open_picker(true, cx),
            }
            return true;
        }
        let Some(picker) = &mut self.picker else {
            return false;
        };
        if k.modifiers != Modifiers::default() {
            return false;
        }
        let rows = self.sources.len() + 1;
        picker.cursor = match key {
            "up" => (picker.cursor + rows - 1) % rows,
            "down" => (picker.cursor + 1) % rows,
            "home" => 0,
            "end" => rows - 1,
            "space" | "enter" | "escape" | "tab" if e.is_held => return true,
            "space" | "enter" => {
                let row = picker.cursor.checked_sub(1);
                let id = row.and_then(|i| self.sources.get(i)).map(|s| s.id.clone());
                self.check(id.as_ref(), cx);
                return true;
            }
            "escape" | "tab" => {
                self.open_picker(false, cx);
                return true;
            }
            _ => return false,
        };
        picker
            .scroll
            .scroll_to_item(picker.cursor.saturating_sub(1));
        cx.notify();
        true
    }

    fn summary(&self) -> String {
        let mut checked = self.sources.iter().filter(|s| s.checked);
        match (checked.next(), checked.count()) {
            (Some(source), 0) => source.label.clone(),
            _ if self.all_checked() => tr("All").to_owned(),
            (first, more) => msg("{} selected", &[&(usize::from(first.is_some()) + more)]),
        }
    }

    /// The button and, while open, the list below it.
    pub(super) fn source_picker(&self, cx: &Context<SearchWindow>) -> Div {
        let ui = Theme::get(cx).ui();
        let summary = self.summary();
        let button = crate::button::button("search-sessions", summary.clone())
            .aria_expanded(self.picker.is_some())
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(ui.control))
            .text_color(rgb(if self.none_checked() {
                ui.warning
            } else {
                ui.text
            }))
            .hover(|s| s.bg(rgb(ui.hover)))
            .when(self.picker.is_none(), |s| {
                s.tooltip(crate::tabs::tip(if cfg!(target_os = "macos") {
                    shortcut("Alt+Down").to_owned()
                } else {
                    format!("Alt+{}", tr("Down"))
                }))
            })
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|search, _, _, cx| {
                if let Section::Find(f) = &mut search.section {
                    f.open_picker(f.picker.is_none(), cx);
                }
            }))
            .child(crate::icon!("terminal", 16.).flex_none())
            .child(div().max_w(px(260.)).truncate().child(summary))
            .child(crate::icon!("chevron-down", 14.).flex_none());
        div()
            .relative()
            .child(button)
            .when_some(self.picker.as_ref(), |s, picker| {
                s.child(
                    div().absolute().top_full().left_0().pt_1().child(
                        deferred(
                            anchored()
                                .snap_to_window_with_margin(context_menu::MENU_MARGIN)
                                .child(self.picker_list(picker, cx)),
                        )
                        .priority(2),
                    ),
                )
            })
    }

    /// A click beside the list closes it and does nothing else.
    pub(super) fn picker_backdrop(&self, cx: &Context<SearchWindow>) -> Option<Div> {
        self.picker.as_ref()?;
        let area =
            div()
                .size_full()
                .occlude()
                .on_any_mouse_down(cx.listener(|search, _, w, cx| {
                    w.prevent_default();
                    if let Section::Find(f) = &mut search.section {
                        f.open_picker(false, cx);
                    }
                }));
        Some(div().absolute().inset_0().child(deferred(area).priority(1)))
    }

    fn picker_list(&self, picker: &Picker, cx: &Context<SearchWindow>) -> gpui::Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let all = self.all_checked();
        let all_button = crate::button::button("all-sessions", tr("All"))
            .aria_toggled(all.into())
            .said_when(picker.cursor == 0, tr("All"))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.))
            .rounded_md()
            .border_1()
            .border_color(rgb(if picker.cursor == 0 {
                ui.link
            } else {
                ui.border
            }))
            .bg(rgb(ui.control))
            .hover(|s| s.bg(rgb(ui.hover)))
            .when(all, |s| {
                s.bg(rgb(ui.accent))
                    .text_color(rgb(ui.on_accent))
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(|s| s.bg(rgb(ui.accent_hover)))
            })
            .tooltip(crate::tabs::tip(shortcut("Alt+A")))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|search, _, _, cx| {
                if let Section::Find(f) = &mut search.section {
                    f.check(None, cx);
                }
            }))
            .child(tr("All"));
        let mut rows = div()
            .id("search-source-rows")
            .max_h(px(330.))
            .overflow_y_scroll()
            .track_scroll(&picker.scroll);
        for (i, source) in self.sources.iter().enumerate() {
            let id = source.id.clone();
            rows = rows.child(
                div()
                    .id(("search-source", i))
                    .role(Role::CheckBox)
                    .aria_label(source.label.clone())
                    .aria_toggled(source.checked.into())
                    .said_when(picker.cursor == i + 1, source.label.clone())
                    .flex()
                    .items_center()
                    .h(px(34.))
                    .gap_2()
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(picker.cursor == i + 1, |s| s.bg(rgb(ui.selected)))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |search, _, _, cx| {
                        if let Section::Find(f) = &mut search.section {
                            f.check(Some(&id), cx);
                        }
                    }))
                    .child(crate::icons::checkbox(source.checked, ui))
                    .child(div().min_w_0().truncate().child(source.label.clone()))
                    .when(source.current, |s| {
                        s.child(
                            div()
                                .flex_none()
                                .text_color(rgb(ui.link))
                                .child(format!("({})", tr("Current"))),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_right()
                            .text_color(rgb(ui.muted))
                            .child(source.metadata.clone()),
                    ),
            );
        }
        context_menu::popup(cx)
            .id("search-sources")
            .role(Role::Group)
            .aria_label(tr("Terminals"))
            .occlude()
            .w(px(420.))
            .gap_1()
            .text_size(ui_text(cx))
            .child(all_button)
            .child(rows)
            .children(crate::scrollbar::vertical(&picker.scroll, cx))
    }
}
