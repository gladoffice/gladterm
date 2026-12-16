use crate::{chat::Harness, tabs::layout::Axis};
use gladterm_control::Action;
use gpui::{Div, div, prelude::*, px, rgb, svg};

pub(super) fn program(cmd: Action, ink: u32) -> Div {
    let image: &[u8] = match cmd {
        Action::NewTab => include_bytes!("../../../../assets/launcher/new-tab.svg"),
        Action::OpenCode => include_bytes!("../../../../assets/launcher/open-code.svg"),
        _ => return Harness::from_action(cmd).unwrap().mark(22.),
    };
    div()
        .size(px(22.))
        .child(svg().data(image).size_full().text_color(rgb(ink)))
}

pub(super) fn target(split: Option<(Axis, bool)>, ink: u32, accent: u32) -> Div {
    let frame = div()
        .w(px(20.))
        .h(px(16.))
        .rounded(px(3.))
        .border_1()
        .border_color(rgb(ink))
        .p(px(2.))
        .flex();
    let fill = div().bg(rgb(accent)).rounded(px(1.));
    let frame = match split {
        None => frame.child(fill.size_full()),
        Some((axis, before)) => frame
            .when(!before, |s| s.justify_end())
            .when(axis == Axis::Down, |s| s.flex_col())
            .child(match axis {
                Axis::Across => fill.w(px(6.)).h_full(),
                Axis::Down => fill.w_full().h(px(4.)),
            }),
    };
    div()
        .size(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .child(frame)
}
