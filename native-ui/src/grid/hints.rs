mod location;
use super::{Cell, Client, Frame, Grid};
use crate::speech::Spoken;
use crate::worker::{FILE, Side};
use crate::{
    Mode,
    i18n::msg,
    tabs::{Action, activity_badge, tip},
    theme::Theme,
    tr,
    views::host::Location as HostPlace,
};
use gpui::{App, Context, Div, div, img, prelude::*, px, rgb};
use location::Location;

impl Frame {
    pub(super) fn uri(&self, (row, col): Cell) -> Option<&str> {
        self.terminal
            .links
            .iter()
            .find(|l| l.row == row && (l.start..l.end).contains(&col))
            .map(|l| l.uri.as_str())
    }

    /// The same without `file://`, which follows the rules of a printed path.
    pub(super) fn web_link(&self, point: Cell) -> Option<&str> {
        self.uri(point).filter(|uri| !uri.starts_with(FILE))
    }
}

pub(crate) fn web_url(uri: &str) -> Option<url::Url> {
    let url = url::Url::parse(uri).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub(super) fn browse(uri: &str, cx: &App) {
    if let Some(url) = web_url(uri) {
        cx.open_url(url.as_str());
    }
}

impl Client {
    /// Whose files the output names.
    pub(super) fn side(&self) -> Side {
        match self.route.host() {
            Some(_) => Side::Host,
            None => Side::Local,
        }
    }

    pub(super) fn location_at(&self, point: Cell, cx: &App) -> Option<Location> {
        let frame = &self.frame;
        let on_host = self.route.host().is_some();
        let side = self.side();
        if !matches!(self.mode, Mode::Terminal)
            || self.view.watching()
            || !(on_host || self.local_terminal(cx))
            || frame.mode("alt")
            || frame.reports_mouse()
        {
            return None;
        }
        if let Some(uri) = frame.uri(point) {
            return Location::of_address(uri, side);
        }
        if frame.separator(point) {
            return None;
        }
        // Reuse the grid's wide-character and soft-wrap aware word boundaries.
        // Skip the walk for ordinary rows without a location suffix.
        if !frame.wraps.contains(&point.0)
            && (point.0 == 0 || !frame.wraps.contains(&(point.0 - 1)))
            && !frame.lines[point.0]
                .iter()
                .any(|r| r.1.contains([':', '#']))
        {
            return None;
        }
        let span = frame.span(point, 2);
        let token = Grid::span_text(frame, span);
        let (start, end) = frame.span(point, 3);
        let line = Grid::span_text(frame, (start, span.1));
        if line.contains(FILE) {
            let whole = Grid::span_text(frame, (start, end));
            let at = Grid::span_text(frame, (start, point)).chars().count();
            if let Some(address) = crate::worker::address_at(&whole, at.saturating_sub(1), side) {
                return Location::of_address(&address, side);
            }
        }
        if line.strip_suffix(&*token).is_none_or(Location::is_rest) {
            return None;
        }
        // Only the host knows its home folder.
        Location::parse(&token).filter(|found| !(on_host && found.path.starts_with("~")))
    }

    pub(super) fn hover_terminal_link(&mut self, point: Cell, cx: &mut Context<Self>) {
        if self.grid.hover_cell == Some(point) {
            return;
        }
        self.grid.hover_cell = Some(point);
        let hint = if let Some(uri) = self.frame.web_link(point) {
            Some(uri.to_owned())
        } else {
            self.location_at(point, cx).map(|location| {
                if let Some(address) = location.address
                    && self.route.host().is_none()
                {
                    return address;
                }
                let action = if self.route.host().is_some() {
                    tr("Ctrl+click to open on the host")
                } else {
                    tr("Ctrl+click to open in Editor")
                };
                format!("{action} · {}:{}", location.path.display(), location.line)
            })
        };
        if self.grid.hovered_link != hint {
            self.grid.hovered_link = hint;
            cx.notify();
        }
    }

    pub(super) fn open_terminal_location(&mut self, location: Location, cx: &mut Context<Self>) {
        if self.route.host().is_none() {
            return self.open_local_location(location, false, cx);
        }
        // Never look for it on this computer.
        if let Some(name) = location.path.to_str() {
            cx.emit(Action::HostLocation(HostPlace {
                name: name.into(),
                line: location.line,
                column: location.column,
            }));
        }
    }

    pub(crate) fn open_chat_path(
        &mut self,
        path: std::path::PathBuf,
        line: usize,
        column: usize,
        cx: &mut Context<Self>,
    ) {
        let location = Location {
            path,
            line,
            column,
            address: None,
        };
        self.open_local_location(location, true, cx);
    }

    fn open_local_location(&mut self, location: Location, chat: bool, cx: &mut Context<Self>) {
        let rx = match self.view.working_directory() {
            Ok(rx) => rx,
            Err(error) => return self.status(error, cx),
        };
        // The conversation can have moved on without its program.
        let live = self.chat.as_ref().and_then(|c| c.live.as_ref());
        let moved = live.and_then(|l| l.directory.clone()).filter(|_| chat);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    // A terminal escape sequence can name any directory. This is
                    // the one of the live foreground process instead.
                    let reply = rx.recv().await.ok().and_then(Result::ok);
                    let cwd = reply.and_then(|r| r.working_directory);
                    let cwd = moved.map(std::path::PathBuf::from).or(cwd).ok_or_else(|| {
                        tr("Cannot read the working folder. Choose a running local terminal.")
                            .to_owned()
                    })?;
                    let address = location.address.is_some();
                    let folder = address
                        .then(|| location.resolve(&cwd, true).ok())
                        .flatten()
                        .filter(|path| path.is_dir());
                    if let Some(folder) = folder {
                        return Ok(Action::ChatPath(folder, 1, 0));
                    }
                    let path = location.resolve(&cwd, chat).map_err(|error| {
                        msg("Cannot preview {}. {}", &[&location.path.display(), &error])
                    })?;
                    let archive = (chat || address)
                        && location.path.to_str().is_some_and(crate::worker::archive)
                        && path.is_file();
                    Ok::<_, String>(if archive {
                        Action::ChatArchive(path)
                    } else if chat {
                        Action::ChatPath(path, location.line, location.column)
                    } else {
                        Action::OpenLocation(path, location.line, location.column)
                    })
                })
                .await;
            let _ = this.update(cx, |page, cx| {
                if page.active
                    && (if chat {
                        page.in_chat()
                    } else {
                        matches!(page.mode, Mode::Terminal)
                    })
                {
                    match result {
                        Ok(action) => cx.emit(action),
                        Err(error) => page.status(error, cx),
                    }
                }
            });
        })
        .detach();
    }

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
                .spoken(text.clone())
                .max_w(px(width * 0.41))
                .truncate()
                .text_color(rgb(color))
                .tooltip(tip(text.clone()))
                .child(text),
        )
    }

    // Pictures now on the terminal's screen that the conversation does not show.
    // Never attribute them to a model turn.
    // Links are left out: messages have their own.
    pub(crate) fn attachments(&self) -> Option<gpui::Stateful<Div>> {
        let frame = &self.frame;
        if !self.in_chat() {
            return None;
        }
        let images = frame.pictures.iter().map(|(_, p)| p.frame(true).0);
        let images: Vec<_> = images.filter(|i| self.conversation.lacks(i)).collect();
        if images.is_empty() {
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
        for image in images {
            bar = bar.child(
                img(image.clone())
                    .object_fit(gpui::ObjectFit::Contain)
                    .flex_none()
                    .w(px(90.))
                    .h(px(60.))
                    .aspect_ratio(1.5),
            );
        }
        Some(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::web_url;

    #[test]
    fn only_plain_web_addresses_reach_the_browser() {
        for uri in ["https://example.test/a?b=c#d", "http://127.0.0.1:8080/"] {
            assert_eq!(web_url(uri).unwrap().as_str(), uri);
        }
        for uri in [
            "",
            "--help",
            "/etc/passwd",
            "//example.test/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,text",
            "ssh://example.test/",
            "other-app://run?command=ls",
            "https://",
            // The part before the @ looks like the host.
            "https://trusted.test@example.test/",
            "https://:secret@example.test/",
        ] {
            assert!(web_url(uri).is_none(), "{uri}");
        }
    }
}
