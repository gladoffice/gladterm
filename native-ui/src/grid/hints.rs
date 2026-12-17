use super::{Cell, Client, Frame};
use crate::{
    Mode,
    tabs::{activity_badge, tip},
    theme::Theme,
    tr,
};
use gpui::{App, Div, div, img, prelude::*, px, rgb};

impl Frame {
    pub(super) fn uri(&self, (row, col): Cell) -> Option<&str> {
        self.terminal
            .links
            .iter()
            .find(|l| l.row == row && (l.start..l.end).contains(&col))
            .map(|l| l.uri.as_str())
    }
}

pub(super) fn browse(uri: &str, cx: &App) {
    if let Ok(url) = url::Url::parse(uri)
        && matches!(url.scheme(), "http" | "https")
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none()
    {
        cx.open_url(url.as_str());
    }
}

impl Client {
    pub(crate) fn report_hint(&self, width: f32, cx: &App) -> Option<gpui::Stateful<Div>> {
        let t = &self.frame.terminal;
        let theme = Theme::get(cx);
        let mut color = theme.ui().link;
        let mut parts = Vec::new();
        if let Some(link) = &self.grid.hovered_link
            && matches!(self.mode, Mode::Terminal)
        {
            parts.push(link.clone());
        } else {
            if let Some(r) = &t.report {
                let (state, ink) = activity_badge(r.state, theme.ui());
                color = ink;
                parts.push(state.into());
                if let Some(percent) = r.progress {
                    parts.push(format!("{percent}%"))
                }
                if !r.label.is_empty() {
                    parts.push(r.label.clone())
                }
            }
            if let Some((kind, n)) = t.progress {
                color = match kind {
                    2 => theme.ui().error,
                    4 => theme.ui().warning,
                    _ => color,
                };
                parts.push(if kind == 3 {
                    tr("Working").into()
                } else {
                    format!("{n}%")
                });
            }
            if let Some(message) = &t.message {
                parts.push(format!("{} · {message}", tr("Message")))
            }
            if t.phase == Some('C') {
                parts.push(tr("Running").to_owned())
            }
            if let Some(code) = t.command_exit
                && code != 0
            {
                parts.push(format!("{} {code}", tr("Failed")))
            }
            if let Some(cwd) = &t.directory {
                parts.push(cwd.clone())
            }
        }
        if parts.is_empty() || width < 310. {
            return None;
        }
        let text = parts.join("  ·  ");
        Some(
            div()
                .id("program-hints")
                .max_w(px(width * 0.41))
                .truncate()
                .text_color(rgb(color))
                .tooltip(tip(text.clone()))
                .child(text),
        )
    }

    // These are current PTY attachments. Never attribute them to a model turn.
    pub(crate) fn attachments(&self, cx: &App) -> Option<gpui::Stateful<Div>> {
        let frame = &self.frame;
        if !self.in_chat() || (frame.pictures.is_empty() && frame.terminal.links.is_empty()) {
            return None;
        }
        let mut bar = div()
            .id("pty-attachments")
            .flex()
            .flex_none()
            .items_center()
            .h(px(65.))
            .gap_2()
            .px_2()
            .overflow_x_scroll()
            .child(crate::icon!("terminal", 16.));
        for (_, picture) in &frame.pictures {
            bar = bar.child(
                img(picture.clone())
                    .object_fit(gpui::ObjectFit::Contain)
                    .flex_none()
                    .w(px(90.))
                    .h(px(60.)),
            );
        }
        let mut seen = std::collections::HashSet::new();
        for (i, l) in frame.terminal.links.iter().enumerate() {
            if !seen.insert(&l.uri) {
                continue;
            }
            let uri = l.uri.clone();
            bar = bar.child(
                div()
                    .id(("pty-link", i))
                    .flex_none()
                    .max_w(px(280.))
                    .truncate()
                    .cursor_pointer()
                    .text_color(rgb(Theme::get(cx).ui().link))
                    .tooltip(tip(uri.clone()))
                    .child(uri.clone())
                    .on_click(move |_, _, cx| browse(&uri, cx)),
            );
        }
        Some(bar)
    }
}
