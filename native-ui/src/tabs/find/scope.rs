//! Keep pending checks local until Apply. Editing the list never reads another PTY.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::tabs) enum Scope {
    Current,
    All,
    Selected,
    Sessions,
}

pub(super) struct Picker {
    checked: Vec<bool>,
    cursor: usize,
    scroll: gpui::ScrollHandle,
}

impl Picker {
    fn toggle(&mut self, index: usize) {
        self.cursor = index;
        self.checked[index] ^= true;
    }
}

impl Find {
    fn choose_scope(&mut self, scope: Scope, cx: &mut Context<Tabs>) {
        if self.input.read(cx).composing() || scope == Scope::Selected && self.picker.is_some() {
            return;
        }
        if scope == Scope::Selected {
            let cursor = self.sources.iter().position(|s| s.current).unwrap();
            let scroll = gpui::ScrollHandle::new();
            scroll.scroll_to_item(cursor);
            self.picker = Some(Picker {
                checked: self.sources.iter().map(|s| s.selected).collect(),
                cursor,
                scroll,
            });
        } else {
            self.picker = None;
            if self.scope != scope {
                self.scope = scope;
                self.reload(cx);
            }
        }
        cx.notify();
    }

    fn finish_picker(&mut self, apply: bool, cx: &mut Context<Tabs>) {
        if apply {
            let picker = self.picker.as_ref().unwrap();
            if !picker.checked.contains(&true) {
                return;
            }
            for (source, &checked) in self.sources.iter_mut().zip(&picker.checked) {
                source.selected = checked;
            }
            self.scope = Scope::Selected;
        }
        self.picker = None;
        if apply {
            self.reload(cx);
        }
        cx.notify();
    }

    pub(super) fn scope_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Tabs>) -> bool {
        let k = &e.keystroke;
        let key = k.key.as_str();
        if k.modifiers == Modifiers::alt() {
            let scope = match key {
                "1" => Scope::Current,
                "2" => Scope::All,
                "3" => Scope::Selected,
                "4" => Scope::Sessions,
                _ => return false,
            };
            if !e.is_held {
                self.choose_scope(scope, cx);
            }
        } else if k.modifiers == Modifiers::default()
            && let Some(p) = &mut self.picker
        {
            match key {
                "up" | "down" => {
                    let n = p.checked.len();
                    p.cursor = (p.cursor + if key == "up" { n - 1 } else { 1 }) % n;
                    p.scroll.scroll_to_item(p.cursor);
                    cx.notify();
                }
                "space" if !e.is_held => {
                    p.toggle(p.cursor);
                    cx.notify();
                }
                "enter" | "escape" if !e.is_held => self.finish_picker(key == "enter", cx),
                "space" | "enter" | "escape" => {}
                _ => return false,
            }
        } else {
            return false;
        }
        cx.stop_propagation();
        true
    }

    pub(super) fn scope_bar(&self, cx: &Context<Tabs>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let active = if self.picker.is_some() {
            Scope::Selected
        } else {
            self.scope
        };
        let item = |scope, label: &'static str, binding: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .aria_toggled((scope == active).into())
                .flex()
                .items_center()
                .gap_2()
                .rounded_md()
                .px_2()
                .py_1()
                .cursor_pointer()
                .bg(rgb(ui.control))
                .text_color(rgb(ui.muted))
                .when(scope == active, |s| {
                    s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
                })
                .hover(|s| s.bg(rgb(ui.hover)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |tabs, _, _, cx| {
                    if let Some(Panel::Find(f)) = &mut tabs.panel {
                        f.choose_scope(scope, cx);
                    }
                }))
                .child(tr(label))
                .child(
                    div()
                        .text_size(crate::theme::ui_text(cx))
                        .opacity(0.8)
                        .child(binding),
                )
        };
        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .text_size(crate::theme::ui_text(cx))
            .child(item(Scope::Current, "Current", "Alt+1"))
            .child(item(Scope::All, "All", "Alt+2"))
            .child(item(Scope::Selected, "Select…", "Alt+3"))
            .child(item(Scope::Sessions, "Sessions", "Alt+4"))
            .when(active == Scope::Selected, |s| {
                let count = match &self.picker {
                    Some(p) => p.checked.iter().filter(|&&b| b).count(),
                    None => self.sources.iter().filter(|s| s.selected).count(),
                };
                s.child(
                    div()
                        .text_color(rgb(ui.muted))
                        .child(msg("{} selected", &[&count])),
                )
            })
    }

    pub(super) fn render_picker(&self, cx: &Context<Tabs>) -> Div {
        let ui = crate::theme::Theme::get(cx).ui();
        let picker = self.picker.as_ref().unwrap();
        let valid = picker.checked.contains(&true);
        let mut rows = div()
            .id("search-sources")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&picker.scroll);
        for (i, source) in self.sources.iter().enumerate() {
            let checked = picker.checked[i];
            rows = rows.child(
                div()
                    .id(("search-source", i))
                    .role(Role::CheckBox)
                    .aria_label(source.label.clone())
                    .aria_toggled(checked.into())
                    .flex()
                    .items_center()
                    .h(px(36.))
                    .gap_3()
                    .px_3()
                    .rounded_md()
                    .cursor_pointer()
                    .when(i == picker.cursor, |s| s.bg(rgb(ui.selected)))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, _, cx| {
                        if let Some(Panel::Find(f)) = &mut tabs.panel
                            && let Some(p) = &mut f.picker
                        {
                            p.toggle(i);
                            cx.notify();
                        }
                    }))
                    .child(crate::icons::checkbox(checked, ui))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(source.label.clone()),
                    )
                    .when(source.current, |s| {
                        s.child(
                            div()
                                .text_size(crate::theme::ui_text(cx))
                                .text_color(rgb(ui.link))
                                .child(tr("Current")),
                        )
                    }),
            );
        }
        let button = |label: &'static str, apply: bool| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .rounded_md()
                .px_3()
                .py_1()
                .bg(rgb(ui.control))
                .when(apply, |s| {
                    s.bg(rgb(ui.accent)).text_color(rgb(ui.on_accent))
                })
                .when(apply && !valid, |s| s.opacity(0.5))
                .when(!apply || valid, |s| {
                    s.cursor_pointer()
                        .hover(|s| s.bg(rgb(if apply { ui.accent_hover } else { ui.hover })))
                })
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |tabs, _, _, cx| {
                    if let Some(Panel::Find(f)) = &mut tabs.panel {
                        f.finish_picker(apply, cx);
                    }
                }))
                .child(tr(label))
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(rows)
            .children(crate::scrollbar::vertical(&picker.scroll, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(crate::theme::ui_text(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(rgb(if valid { ui.muted } else { ui.warning }))
                            .child(tr(if valid {
                                "Up/Down   Move    Space   Select"
                            } else {
                                "Select at least one terminal."
                            })),
                    )
                    .child(button("Cancel", false))
                    .child(button("Apply", true)),
            )
    }
}
