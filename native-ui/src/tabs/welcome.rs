//! Shared empty workspace and Settings → About content.
use super::{Action, Tabs, layout::Rect, tip};
use crate::{i18n::tr, theme::Color};
use gpui::{App, Context, Window, div, prelude::*, px, rgb};
use std::{borrow::Cow, sync::Arc};

// Scaling a large SVG texture down to a small icon skips edge coverage samples.
// Rasterize at the display's pixel size and reuse the result across frames.
#[derive(Default)]
pub(super) struct Logo(Option<(Artwork, Arc<gpui::RenderImage>)>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Artwork {
    Mark,
    Black,
    White,
}

impl Logo {
    pub(super) fn render(
        &mut self,
        artwork: Artwork,
        height: f32,
        window: &mut Window,
        cx: &App,
    ) -> gpui::Img {
        let width = match artwork {
            Artwork::Mark => height,
            _ => height * 148.46 / 34.,
        };
        let pixels =
            |n: f32| gpui::DevicePixels::from((n * window.scale_factor()).round().max(1.) as i32);
        let size = gpui::size(pixels(width), pixels(height));
        if let Some((_, stale)) = self
            .0
            .take_if(|(kind, image)| *kind != artwork || image.size(0) != size)
        {
            let _ = window.drop_image(stale);
        }
        let (_, image) = self.0.get_or_insert_with(|| {
            const LOCKUP: &str = include_str!("../../../assets/gladterm-horizontal.svg");
            let svg = match artwork {
                Artwork::Mark => Cow::Borrowed(include_str!("../../../assets/gladterm.svg")),
                Artwork::Black => Cow::Borrowed(LOCKUP),
                Artwork::White => Cow::Owned(LOCKUP.replace("#000000", "#FFFFFF")),
            };
            let renderer = cx.svg_renderer();
            let tree = renderer
                .parse_svg(svg.as_bytes())
                .expect("bundled GladTerm logo");
            let image = renderer
                .render_parsed(&tree, gpui::SvgSize::ExactSize(size))
                .expect("valid logo size");
            (artwork, image)
        });
        gpui::img(image.clone()).w(px(width)).h(px(height))
    }

    pub(super) fn welcome(
        &mut self,
        rect: Rect,
        background: Color,
        window: &mut Window,
        cx: &App,
        actions: Option<gpui::Div>,
    ) -> gpui::Div {
        let about = actions.is_none();
        let theme = crate::theme::Theme::get(cx);
        let height = 68_f32.min(rect.w * 0.18).min(rect.h * 0.25);
        let artwork = if background.is_light() {
            Artwork::Black
        } else {
            Artwork::White
        };
        let logo = self.render(artwork, height, window, cx);
        let ui = theme.ui();
        let link = |label: &'static str, url: &'static str| {
            div()
                .id(url)
                .role(gpui::Role::Link)
                .aria_label(label)
                .cursor_pointer()
                .line_height(crate::theme::ui_text(cx) + px(8.))
                .text_color(rgb(ui.link))
                .hover(|s| s.underline().text_color(rgb(ui.link)))
                .tooltip(tip(url))
                .child(label)
                .on_click(move |_, _, cx| cx.open_url(url))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .child(logo.mb(px(12.)))
            .children(actions)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(18.))
                    .child(link(tr("Homepage"), "https://gladterm.com/"))
                    .child(link(tr("Documentation"), "https://gladterm.com/docs/"))
                    .child(link("GitHub", "https://github.com/gladoffice/gladterm")),
            )
            .child(
                div().flex().gap(px(18.)).children(
                    [
                        (
                            concat!("v", env!("CARGO_PKG_VERSION")),
                            "https://github.com/gladoffice/gladterm/releases",
                        ),
                        (
                            "NOTICE.md",
                            "https://github.com/gladoffice/gladterm/blob/main/NOTICE.md",
                        ),
                        (
                            "FFmpeg",
                            "https://github.com/gladoffice/gladterm/blob/main/licenses/FFmpeg.txt",
                        ),
                    ]
                    // An empty window shows only the version.
                    .into_iter()
                    .take(if about { 3 } else { 1 })
                    .map(|(label, url)| link(label, url).text_color(rgb(ui.muted))),
                ),
            )
    }
}

/// Without the button for the sidebar while that is open.
pub(super) fn workspace_actions(sidebar: bool, cx: &Context<Tabs>) -> gpui::Div {
    let ui = crate::theme::Theme::get(cx).ui();
    let button = |id: &'static str, label: &'static str, icon: gpui::Div| {
        crate::button::button(id, label)
            .flex()
            .items_center()
            .gap_2()
            .rounded_lg()
            .px_4()
            .py_2()
            .line_height(crate::theme::ui_text(cx) + px(6.))
            .child(icon)
            .child(label)
    };
    div()
        .flex()
        .flex_wrap()
        .justify_center()
        .gap_3()
        .child(
            button(
                "welcome-new",
                tr("New terminal"),
                crate::icon!("terminal", 18.),
            )
            .bg(rgb(ui.accent))
            .text_color(rgb(ui.on_accent))
            .hover(|s| s.bg(rgb(ui.accent_hover)))
            .on_click(cx.listener(|tabs, _, w, cx| tabs.choose_action(Action::Open, w, cx))),
        )
        .children((!sidebar).then(|| {
            button(
                "welcome-sidebar",
                tr("Show sidebar"),
                crate::icon!("panel-left", 18.),
            )
            .bg(rgb(ui.control))
            .text_color(rgb(ui.text))
            .hover(|s| s.bg(rgb(ui.hover)))
            .on_click(cx.listener(|tabs, _, w, cx| tabs.add_sidebar(w, cx)))
        }))
}
