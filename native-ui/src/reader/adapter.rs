//! Native controls are separate from Markdown and all plugin-rendered content.
use super::{Client, chat::action};
use crate::{
    Mode, Projection,
    chat::Blocker,
    i18n::tr,
    worker::{acp, profile::Detector},
};
use gpui::{Context, Div, FontWeight, div, prelude::*, px, rgb};

impl Client {
    fn adapter_info(&self, blocker: Option<&Blocker>) -> Vec<(&'static str, String)> {
        let c = self.chat.as_ref().unwrap();
        let h = &c.harness;
        let Mode::Reader(Projection::Events {
            target,
            filter,
            review,
            ..
        }) = &self.mode
        else {
            unreachable!()
        };
        let name = &self.feed.as_ref().unwrap().plugin;
        let source = if h.is_acp() {
            "ACP v1  ·  stdio JSON-RPC".into()
        } else if name == "claude" {
            tr("Claude Code hooks").into()
        } else if name == "codex" {
            "Codex app-server".into()
        } else {
            std::path::Path::new(name)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        let delivery = match &h.detector {
            Detector::Acp => "Direct prompt  ·  tool permissions in Chat",
            Detector::Native(_) => "Guarded PTY  ·  permissions in Terminal",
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
                "Foreground",
                target
                    .as_ref()
                    .map(|t| t.program.clone())
                    .unwrap_or_else(|| tr("No active input target").into()),
            ),
            (
                "Chat hooks",
                tr(if filter.is_some() { "Enabled" } else { "None" }).into(),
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
        let info = self.adapter_info(blocker);
        let panel = div()
            .flex()
            .flex_col()
            .min_h_0()
            .px_5()
            .py_2()
            .bg(rgb(0x162231))
            .border_b_1()
            .border_color(rgb(0x30445b))
            .text_size(px(13.))
            .line_height(px(20.))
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
                            .child(tr("Chat adapter")),
                    )
                    .child(
                        action("Copy details").on_click(cx.listener(|client, _, _, cx| {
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
                    .child(action("×").on_click(cx.listener(|client, _, _, cx| {
                        client.chat.as_mut().unwrap().details_open = false;
                        cx.notify();
                    }))),
            );
        let mut details = div().id("adapter-details").min_h_0().overflow_y_scroll();
        for (key, value) in info {
            details = details.child(
                div()
                    .flex()
                    .child(
                        div()
                            .w(px(108.))
                            .flex_none()
                            .text_color(rgb(0x8fa8c6))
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
                                0xe3edf9
                            }))
                            .child(value),
                    ),
            );
        }
        panel.child(details)
    }

    pub(super) fn permission_panel(&self, p: &acp::Review, cx: &Context<Self>) -> Div {
        let key = p.key;
        let control = |label, allow| {
            action(label)
                .text_color(rgb(if allow { 0x151b26 } else { 0xf5c1a0 }))
                .bg(rgb(if allow { 0xfac18a } else { 0x352c2d }))
                .hover(|s| {
                    s.bg(rgb(if allow { 0xffd5aa } else { 0x514042 }))
                        .text_color(rgb(if allow { 0x0f172a } else { 0xffffff }))
                })
                .on_click(cx.listener(move |client, event: &gpui::ClickEvent, w, cx| {
                    if event.click_count() == 1
                        && client
                            .chat
                            .as_ref()
                            .and_then(|c| c.review.as_ref())
                            .is_some_and(|p| p.key == key)
                    {
                        client.acp_command(acp::Command::Decide { key, allow }, w, cx);
                    }
                }))
        };
        let details = div()
            .id(("request", key))
            .max_h(px((self.area.unwrap().h * 0.28).min(210.)))
            .overflow_y_scroll()
            .overflow_x_scroll()
            .text_color(rgb(0xeee4d9))
            .font_family(crate::MONO)
            .text_size(px(13.))
            .line_height(px(18.))
            .whitespace_nowrap()
            .child(p.detail.clone());
        div()
            .flex_none()
            .mx_3()
            .mb_2()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(rgb(0x92613c))
            .bg(rgb(0x241f20))
            .child(
                div()
                    .text_size(px(14.))
                    .mb_1()
                    .text_color(rgb(0xffc690))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Tool permission requested")),
            )
            .child(details)
            .child(
                div()
                    .id(("decide", key))
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap_2()
                    .mt_2()
                    .child(
                        div()
                            .truncate()
                            .flex_1()
                            .text_size(px(12.))
                            .text_color(rgb(0xc2b1a3))
                            .child(tr("Scroll to review the full request")),
                    )
                    .child(control("Reject", false))
                    .when(p.can_allow, |row| row.child(control("Allow once", true))),
            )
    }
}
