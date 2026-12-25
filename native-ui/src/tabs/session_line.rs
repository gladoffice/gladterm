//! What a row of Sessions and one of the Notifications window share: the logo of a session and
//! two lines of text beside it.
use super::{board::label, path_end, titles::Mark};
use crate::{icon, overview::Summary, theme::Theme};
use gpui::{App, Div, FontWeight, SharedString, div, prelude::*, rgb};

/// What an entry of the Notifications window keeps of its session, which can end before the
/// user reads the entry.
#[derive(Clone, PartialEq)]
pub(super) struct About {
    /// The service. Another one uses the same numbers.
    pub instance: String,
    pub number: u64,
    pub name: Option<String>,
    pub path: Option<String>,
    /// Whether the path is one of this computer.
    pub local: bool,
    pub program: String,
    pub mark: Mark,
}

impl About {
    pub fn of(entry: &Summary) -> Self {
        Self {
            instance: String::new(),
            number: entry.id,
            name: None,
            path: entry.directory.clone(),
            local: false,
            program: label(entry).to_owned(),
            mark: Mark::of(entry.agent.as_deref(), None),
        }
    }
}

/// A session without a logo has the icon of a terminal in the same place.
pub(super) fn logo(mark: &Mark) -> Div {
    mark.sized(18.)
}

/// The number, or the name with the number behind it.
pub(super) fn name(name: Option<&str>, number: u64, bold: bool, cx: &App) -> Div {
    let named = name.is_some();
    let number = number.to_string();
    let first = name.map_or_else(|| number.clone(), str::to_owned);
    div()
        .flex()
        .gap_1()
        .when(!named, |s| s.flex_none())
        .child(
            div()
                .min_w_0()
                .truncate()
                .when(bold, |s| s.font_weight(FontWeight::SEMIBOLD))
                .child(first),
        )
        .when(named, |s| {
            s.child(
                div()
                    .flex_none()
                    .text_color(rgb(Theme::get(cx).ui().muted))
                    .child(number),
            )
        })
}

pub(super) fn status((text, color): (&'static str, u32)) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .text_color(rgb(color))
        .child(icon!("circle-fill", 7.).flex_none())
        .child(div().min_w_0().truncate().child(text))
}

/// The end of a line that gives way to its start.
pub(super) fn rest(text: Div) -> Div {
    div().flex().flex_1().min_w_0().justify_end().child(text)
}

pub(super) fn path(path: impl Into<SharedString>) -> Div {
    rest(path_end(path))
}

pub(super) fn line(start: Div, end: Div) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .overflow_hidden()
        .child(start.min_w_0())
        .child(end)
}

pub(super) fn lines(first: Div, second: Div) -> Div {
    div().flex_1().min_w_0().child(first).child(second)
}
