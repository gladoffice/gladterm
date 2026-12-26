use crate::tabs::layout::Axis;
use gpui::{Div, div, prelude::*, px, rgb, svg};

pub(super) fn terminal(ink: u32) -> Div {
    let image: &[u8] = include_bytes!("../../../../assets/terminal.svg");
    div()
        .size(px(22.))
        .child(svg().data(image).size_full().text_color(rgb(ink)))
}

pub(super) fn target(split: Option<(Axis, bool)>, ink: u32) -> gpui::Div {
    match split {
        None => crate::icon!("app-window", 22.),
        Some((Axis::Across, true)) => crate::icon!("panel-left", 22.),
        Some((Axis::Across, false)) => crate::icon!("panel-right", 22.),
        Some((Axis::Down, true)) => crate::icon!("panel-top", 22.),
        Some((Axis::Down, false)) => crate::icon!("panel-bottom", 22.),
    }
    .text_color(rgb(ink))
}

pub(super) fn fixed(side: super::Side, ink: u32) -> Div {
    use super::Side;
    let data: &[u8] = match side {
        Side::Left => include_bytes!("../../../../assets/fixed-left.svg"),
        Side::Right => include_bytes!("../../../../assets/fixed-right.svg"),
        Side::Bottom => include_bytes!("../../../../assets/fixed-bottom.svg"),
    };
    div()
        .size(px(22.))
        .child(svg().data(data).size_full().text_color(rgb(ink)))
}

/// Marks an agent that opens Chat over ACP, across the lower edge of its tile.
pub(super) fn acp(theme: &crate::theme::UiColors) -> Div {
    div()
        .absolute()
        .bottom(px(1.))
        .right(px(1.))
        .px(px(2.))
        .rounded_sm()
        .bg(rgb(theme.selected))
        .text_size(px(8.))
        .line_height(px(10.))
        .text_color(rgb(theme.text))
        .child("ACP")
}
