//! What every button shares: an identity, a role, a spoken label and a pointer.
//! Callers own size, colors and whether a press may take keyboard focus.
use crate::theme::Theme;
use gpui::{
    App, Div, ElementId, MouseButton, Role, SharedString, Stateful, div, prelude::*, px, rgb,
};

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .cursor_pointer()
}

/// The rounded container around the touching buttons of a mode switch.
pub fn switch(padding: f32, cx: &App) -> Div {
    div()
        .flex_none()
        .flex()
        .p(px(padding))
        .rounded_lg()
        .bg(rgb(Theme::get(cx).background.0))
}

/// One mode in a [`switch`]. The accent fills the current one.
pub fn mode(label: &'static str, icon: Div, size: f32, selected: bool, cx: &App) -> Stateful<Div> {
    let theme = Theme::get(cx);
    let text = crate::i18n::tr(label);
    button(label, text)
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .tooltip(crate::tabs::tip(text))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .map(|s| {
            if selected {
                s.bg(rgb(theme.accent.0))
                    .text_color(rgb(theme.accent.ink(0xffffff)))
            } else {
                s.text_color(rgb(theme.foreground.0))
                    .hover(|s| s.bg(rgb(theme.background.mix(theme.accent, 20).0)))
            }
        })
        .child(icon)
}
