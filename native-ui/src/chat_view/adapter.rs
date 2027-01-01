//! Native controls are separate from Markdown and all plugin-rendered content.
use super::unread::too_soon;
use super::{
    Client,
    chat::{action, button_frame, close_button},
};
use crate::speech::Spoken;
use crate::{
    Mode, Projection,
    chat::Blocker,
    i18n::{msg, tr},
    theme::{Preferences, Theme, UiColors},
    worker::{acp, profile::Detector},
};
use gpui::{
    Context, Div, FocusHandle, FontWeight, KeyDownEvent, Modifiers, MouseButton, ScrollHandle,
    Window, accesskit::Live, div, prelude::*, px, rgb,
};

/// The keyboard in the card of one request. It gets there only by the command
/// of the user. The card of another request starts without it.
pub(crate) struct PermissionKeys {
    request: u64,
    /// Reject and Allow once.
    buttons: [FocusHandle; 2],
    scroll: ScrollHandle,
}

/// A request for a permission looks the same from every program.
pub(super) fn permission_colors(ui: UiColors) -> UiColors {
    UiColors {
        warning: 0xffc690,
        panel: 0x241f20,
        control: 0x352c2d,
        border: 0x92613c,
        selected: 0x43342f,
        hover: 0x514042,
        text: 0xeee4d9,
        muted: 0xc2b1a3,
        accent: 0xfac18a,
        on_accent: 0x151b26,
        accent_hover: 0xffd5aa,
        ..ui
    }
}

impl acp::Status {
    fn context(&self) -> Option<(u64, u64, f32)> {
        let used = self.used?;
        let size = self.size.filter(|&n| n > 0)?;
        Some((used, size, used as f32 / size as f32))
    }

    fn details(&self, live: bool) -> Vec<(&'static str, String)> {
        let mut rows = vec![];
        for (key, value) in [
            ("Model", &self.model),
            ("Mode", &self.mode),
            ("Effort", &self.effort),
        ] {
            if let Some(value) = value {
                rows.push((key, value.clone()));
            }
        }
        if let Some((used, size, ratio)) = self.context() {
            rows.push((
                "Context",
                format!("{used} / {size}   ·   {:.1}%", ratio * 100.),
            ));
        }
        for (key, value) in [
            ("Last input", self.input),
            ("Last output", self.output),
            ("Last turn", self.total),
        ] {
            if let Some(n) = value {
                rows.push((key, msg("{} tokens", &[&n])));
            }
        }
        if let Some(cost) = &self.cost {
            rows.push(("Session cost", cost.clone()));
        }
        if let Some(count) = self.children {
            rows.push(("Child sessions seen", count.to_string()));
        }
        if live {
            if let Some(count) = self.running_children {
                rows.push(("Running child sessions", count.to_string()));
            }
            if let Some([running, pending]) = self.tools {
                rows.push((
                    "Tool calls",
                    msg("{} running   ·   {} pending", &[&running, &pending]),
                ));
            }
        }
        if let Some([active, done, all]) = self.plan {
            rows.push((
                "Plan",
                msg(
                    "{} in progress   ·   {}/{} completed",
                    &[&active, &done, &all],
                ),
            ));
        }
        rows
    }
}

impl Client {
    pub(super) fn acp_status(&self, cx: &Context<Self>) -> Option<gpui::Stateful<Div>> {
        let chat = self.chat.as_ref()?;
        if !chat.harness.has_helper() {
            return None;
        }
        let live = chat.live.as_ref()?;
        let metrics = live.metrics.as_deref();
        let folder = chat.directory.as_deref().map(|dir| {
            std::path::Path::new(dir)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(dir)
        });
        if metrics.is_none() && folder.is_none() {
            return None;
        }
        let ui = Theme::get(cx).ui();
        let prefs = cx.global::<Preferences>();
        let width = self.area.unwrap().w;
        let mut row = div()
            .id("acp-status")
            .role(gpui::Role::Button)
            .aria_label(tr("Adapter"))
            .aria_expanded(chat.details_open)
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px_3()
            .py_1()
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.muted))
            .font(crate::fonts::Face::Status.font(prefs))
            .text_size(px(prefs.status_size.into()))
            .line_height(px(f32::from(prefs.status_size) + 6.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ui.hover)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|client, _, _, cx| client.toggle_adapter(cx)));
        if let Some(m) = metrics {
            if let Some(mode) = &m.mode {
                row = row.child(
                    div()
                        .px_2()
                        .rounded_md()
                        .bg(rgb(ui.selected))
                        .text_color(rgb(ui.link))
                        .max_w(px(width * 0.25))
                        .truncate()
                        .child(mode.clone()),
                );
            }
            if let Some(model) = &m.model {
                row = row.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(ui.text))
                        .child(model.clone()),
                );
            }
            if width >= 480.
                && let Some(effort) = &m.effort
            {
                row = row.child(div().truncate().child(effort.clone()));
            }
        }
        row = row.child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(folder.unwrap_or_default().to_owned()),
        );
        if let Some(m) = metrics {
            if width >= 760. {
                let active = self.frame.exit.is_none() && live.issue.is_none();
                let progress = if active && let Some(count @ 1..) = m.running_children {
                    Some(msg("Children · {} running", &[&count]))
                } else if active && let Some([running, pending]) = m.tools {
                    Some(if running > 0 {
                        msg("Tools · {} running", &[&running])
                    } else {
                        msg("Tools · {} pending", &[&pending])
                    })
                } else {
                    m.plan
                        .map(|[count, _, _]| msg("Plan · {} active", &[&count]))
                };
                if let Some(text) = progress {
                    row = row.child(div().flex_none().child(crate::speech::text(text)));
                }
            }
            if width >= 680.
                && let Some(cost) = &m.cost
            {
                row = row.child(div().flex_none().child(cost.clone()));
            }
            if let Some((_, _, ratio)) = m.context() {
                if width >= 560. {
                    row = row.child(tr("Context")).child(
                        div()
                            .w(px(52.))
                            .h(px(5.))
                            .rounded_full()
                            .bg(rgb(ui.border))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(gpui::relative(ratio.min(1.)))
                                    .bg(rgb(ui.link)),
                            ),
                    );
                }
                row = row.child(
                    div()
                        .flex_none()
                        .child(crate::speech::text(format!("{:.0}%", ratio * 100.))),
                );
            }
        }
        Some(row)
    }

    fn adapter_info(&self, blocker: Option<&Blocker>) -> Vec<(&'static str, String)> {
        let c = self.chat.as_ref().unwrap();
        let h = &c.harness;
        let Mode::Chat(Projection::Events {
            target,
            channel,
            review,
            ..
        }) = &self.mode
        else {
            unreachable!()
        };
        let name = &self.feed.as_ref().unwrap().plugin;
        let source = if self.direct_group().is_some() {
            if let Some(crate::feed::Review::Transcript(session)) = review {
                session.source().into()
            } else {
                tr("Terminal").into()
            }
        } else if h.is_acp() {
            "ACP v1  ·  stdio JSON-RPC".into()
        } else if name == "claude" {
            tr("Claude Code hooks").into()
        } else if name == "codex" {
            "Codex app-server".into()
        } else if h.is_opencode() {
            "OpenCode API  ·  /api/event".into()
        } else {
            std::path::Path::new(name)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let delivery = match &h.detector {
            Detector::Acp(_) | Detector::Native(crate::chat::Harness::OpenCode) => {
                "Direct prompt  ·  tool permissions in Chat"
            }
            Detector::Native(_) => "Guarded PTY  ·  permissions in Chat or Terminal",
            Detector::Exact(_) => "Single line  ·  fixed PTY prompt",
            Detector::Draft => "Draft only  ·  copy and paste in Terminal",
        };
        let diagnostic = match blocker {
            Some(Blocker::OriginalDraft(_)) => {
                "There is text in the original input. Use F6 to review and clear it."
            }
            Some(b) => b.message(),
            None => "Ready to send",
        };
        let mut rows = vec![
            ("Events", source),
            ("Input", tr(delivery).into()),
            (
                "Foreground program",
                target
                    .as_ref()
                    .map(|t| t.program.clone())
                    .unwrap_or_else(|| tr("No active input target").into()),
            ),
            (
                "Chat hooks",
                tr(if channel.as_ref().is_some_and(|c| c.hooked) {
                    "Enabled"
                } else {
                    "None"
                })
                .into(),
            ),
            ("Sending", tr(diagnostic).into()),
        ];
        if c.state.idle && review.is_none() && !h.draft_only() {
            rows.push((
                "Event log",
                tr("Waiting for a complete, writable update. Press F5 to reload.").into(),
            ));
        }
        rows
    }

    pub(super) fn adapter_panel(&self, blocker: Option<&Blocker>, cx: &Context<Self>) -> Div {
        let mut info = self.adapter_info(blocker);
        let chat = self.chat.as_ref().unwrap();
        // Keep local paths and agent-supplied values out of Copy details.
        if let Some(live) = &chat.live
            && let Some(metrics) = &live.metrics
        {
            info.extend(metrics.details(self.frame.exit.is_none() && live.issue.is_none()));
        }
        if let Some(directory) = &chat.directory {
            info.push(("Working directory", directory.clone()));
        }
        let ui = Theme::get(cx).ui();
        let panel = div()
            .flex()
            .flex_col()
            .min_h_0()
            .px_5()
            .py_2()
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.text))
            .border_b_1()
            .border_color(rgb(ui.border))
            .text_size(crate::theme::ui_text(cx))
            .line_height(crate::theme::ui_text(cx) + px(6.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(crate::speech::text(tr("Chat adapter"))),
                    )
                    .child(
                        action(cx, "Copy details").on_click(cx.listener(|client, _, _, cx| {
                            let blocker = client.send_blocker();
                            let text = client
                                .adapter_info(blocker.as_ref())
                                .into_iter()
                                .map(|(key, value)| format!("{}   {value}", tr(key)))
                                .collect::<Vec<_>>()
                                .join("\n");
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                            client.status(
                                "Adapter details copied. No draft or conversation text included.",
                                cx,
                            );
                        })),
                    )
                    .child(close_button(cx).on_click(cx.listener(|client, _, _, cx| {
                        client.chat.as_mut().unwrap().details_open = false;
                        cx.notify();
                    }))),
            );
        let mut details = div().id("adapter-details").min_h_0().overflow_y_scroll();
        for (i, (key, value)) in info.into_iter().enumerate() {
            details = details.child(
                div()
                    .id(("detail", i))
                    .spoken(format!("{}: {value}", tr(key)))
                    .flex()
                    .child(
                        div()
                            .w(px(136.))
                            .flex_none()
                            .text_color(rgb(ui.muted))
                            .child(tr(key)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .text_color(rgb(if key == "Sending" && blocker.is_some() {
                                0xffc690
                            } else {
                                ui.text
                            }))
                            .child(value),
                    ),
            );
        }
        panel.child(crate::scrollbar::Panel(details))
    }

    /// What a program asks to do, in the font of the terminal.
    pub(super) fn request_details(
        &self,
        key: u64,
        spoken: String,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let line = crate::theme::terminal_text(cx) + px(5.);
        // Even a low pane shows two lines above the answers.
        let height = px((self.area.unwrap().h * 0.28).min(210.)).max(line * 2.);
        div()
            .id(("request", key))
            .spoken(spoken)
            .max_h(height)
            .pr_3()
            .overflow_y_scroll()
            .text_color(rgb(ui.text))
            .font(crate::fonts::Face::Terminal.current(cx))
            .text_size(crate::theme::terminal_text(cx))
            .line_height(line)
            .whitespace_normal()
    }

    /// The request that Chat shows as a card.
    pub(crate) fn permission_request(&self) -> Option<&acp::Review> {
        let review = self.chat.as_ref()?.review.as_ref()?;
        (self.in_chat() && !self.view.watching() && self.frame.exit.is_none()).then_some(review)
    }

    /// Move the keyboard to Reject, or back to the composer.
    pub(crate) fn focus_permission(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(request) = self.permission_request().map(|p| p.key) else {
            return;
        };
        if self.permission_focused(w) {
            return self.conversation.focus_input(w, cx);
        }
        let keys = PermissionKeys {
            request,
            buttons: [cx.focus_handle(), cx.focus_handle()],
            scroll: ScrollHandle::new(),
        };
        w.focus(&keys.buttons[0], cx);
        self.chat.as_mut().unwrap().keys = Some(keys);
        cx.notify();
    }

    pub(super) fn permission_focused(&self, w: &Window) -> bool {
        let keys = self.chat.as_ref().and_then(|chat| chat.keys.as_ref());
        keys.is_some_and(|keys| keys.buttons.iter().any(|b| b.is_focused(w)))
    }

    /// Take the keyboard from a request that is gone. Keys still on their way
    /// were meant for it, not for a draft or the next request.
    pub(super) fn sync_permission(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let shown = self.permission_request().map(|p| p.key);
        let keys = self.chat.as_ref().and_then(|chat| chat.keys.as_ref());
        if keys.is_some_and(|keys| Some(keys.request) != shown) {
            self.leave_permission(w, cx);
        }
    }

    fn leave_permission(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.permission_focused(w) {
            self.conversation.catch_keys(w, cx);
        }
        if let Some(chat) = &mut self.chat {
            chat.keys = None;
        }
        cx.notify();
    }

    /// GPUI presses the focused button when Enter or Space is released.
    fn permission_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let allows = self.permission_request().is_some_and(|p| p.can_allow);
        let Some(keys) = self.chat.as_ref().and_then(|chat| chat.keys.as_ref()) else {
            return;
        };
        let modifiers = e.keystroke.modifiers;
        let plain = modifiers == Modifiers::default();
        let allow = keys.buttons[1].is_focused(w);
        let next = match e.keystroke.key.as_str() {
            "enter" | "space" if plain && !e.is_held => return,
            // The key was pressed for something else.
            "enter" | "space" => allow,
            "left" | "up" if plain => false,
            "right" | "down" if plain => true,
            "tab" if plain || modifiers == Modifiers::shift() => !allow,
            "pageup" | "pagedown" if plain => {
                let page = keys.scroll.bounds().size.height * 0.9;
                let page = if e.keystroke.key == "pageup" {
                    page
                } else {
                    -page
                };
                let mut offset = keys.scroll.offset();
                offset.y = (offset.y + page).clamp(-keys.scroll.max_offset().y, px(0.));
                keys.scroll.set_offset(offset);
                allow
            }
            "escape" if plain => {
                self.conversation.focus_input(w, cx);
                cx.notify();
                return cx.stop_propagation();
            }
            _ => return,
        };
        let button = keys.buttons[usize::from(next && allows)].clone();
        w.focus(&button, cx);
        cx.notify();
        cx.stop_propagation();
    }

    pub(super) fn permission_panel(
        &self,
        p: &acp::Review,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let key = p.key;
        let ui = permission_colors(Theme::get(cx).ui());
        let keys = self.chat.as_ref().and_then(|chat| chat.keys.as_ref());
        let keys = keys.filter(|keys| keys.request == key);
        let control = |label, allow| {
            button_frame(cx, label)
                .child(tr(label))
                .when_some(keys, |button, keys| {
                    crate::button::first_stop(button, &keys.buttons[usize::from(allow)], cx)
                })
                .text_color(rgb(if allow { ui.on_accent } else { 0xf5c1a0 }))
                .bg(rgb(if allow { ui.accent } else { ui.control }))
                .hover(|s| {
                    s.bg(rgb(if allow { ui.accent_hover } else { ui.hover }))
                        .text_color(rgb(if allow { 0x0f172a } else { 0xffffff }))
                })
                .on_click(cx.listener(move |client, event: &gpui::ClickEvent, w, cx| {
                    if event.click_count() == 1
                        && !too_soon(event, client.unread())
                        && client
                            .chat
                            .as_ref()
                            .and_then(|c| c.review.as_ref())
                            .is_some_and(|p| p.key == key)
                    {
                        client.acp_command(acp::Command::Decide { key, allow }, w, cx);
                        client.leave_permission(w, cx);
                    }
                }))
        };
        // Twelve characters and a gap.
        let column = crate::theme::terminal_text(cx) * 8.;
        let mut spoken = p.detail.clone();
        for (label, value) in &p.fields {
            spoken.push_str(&format!("\n{label} {value}"));
        }
        let details = self
            .request_details(key, spoken, ui, cx)
            .when(!p.detail.is_empty(), |s| s.child(p.detail.clone()))
            // A wrapped value stays in its column. It cannot look like a label.
            .children(p.fields.iter().map(|(label, value)| {
                div()
                    .flex()
                    .child(
                        div()
                            .flex_none()
                            .w(column)
                            .max_w(gpui::relative(0.4))
                            .child(label.clone()),
                    )
                    .child(div().flex_1().min_w_0().child(value.clone()))
            }));
        let title = tr("Tool permission requested");
        div()
            .id(("permission", key))
            .role(gpui::Role::AlertDialog)
            .aria_label(title)
            .map(|s| super::form::card(s, ui))
            .child(
                div()
                    .id("permission-title")
                    .spoken(title)
                    .announced(Live::Assertive)
                    .text_size(crate::theme::ui_text(cx))
                    .mb_1()
                    .text_color(rgb(ui.warning))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(match keys {
                Some(keys) => details
                    .track_scroll(&keys.scroll)
                    .child(crate::scrollbar::always(&keys.scroll, cx))
                    .into_any_element(),
                None => crate::scrollbar::Reading(details).into_any_element(),
            })
            .child(
                div()
                    .id(("decide", key))
                    .capture_key_down(cx.listener(Self::permission_key))
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap_2()
                    .mt_2()
                    .child(
                        div()
                            .truncate()
                            .flex_1()
                            .text_size(crate::theme::ui_text(cx))
                            .text_color(rgb(ui.muted))
                            .child(tr("Scroll to review the full request")),
                    )
                    .child(control("Reject", false))
                    .when(p.can_allow, |row| row.child(control("Allow once", true))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::acp::Status;

    #[test]
    fn acp_details_only_show_reported_values() {
        let mut status = Status {
            used: Some(12),
            size: Some(0),
            ..Status::default()
        };
        assert!(status.details(true).is_empty());
        status.size = Some(48);
        status.total = Some(100);
        assert_eq!(status.context(), Some((12, 48, 0.25)));
        let rows = status.details(true);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].1, "12 / 48   ·   25.0%");
        assert_eq!(rows[1].0, "Last turn");
        status.children = Some(3);
        status.running_children = Some(1);
        status.tools = Some([2, 1]);
        assert_eq!(
            status.details(true)[3],
            ("Running child sessions", "1".into())
        );
        let stopped = status.details(false);
        assert_eq!(stopped.len(), 3);
        assert_eq!(stopped[2], ("Child sessions seen", "3".into()));
    }
}
