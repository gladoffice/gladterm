//! One invitation opens one restricted viewer. The host owns the terminal grid.
use super::Helper;
use crate::{
    chat_view::Draft,
    i18n::{msg, tr},
    theme::Theme,
};
use async_io::{Async, Timer};
use futures_lite::{
    future,
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
};
use gpui::{Context, Entity, Render, Task, Window, div, prelude::*, px, rgb};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    process::{ChildStdin, ChildStdout, Stdio},
    time::Duration,
};

#[derive(Deserialize)]
struct Entry {
    id: u64,
    program: Option<String>,
}

#[derive(Deserialize)]
struct Frame {
    controlled: bool,
    revision: u64,
    text: String,
    offset: u32,
    exit: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply {
    Rejected {
        #[serde(rename = "error")]
        _reason: String,
    },
    Ok {
        result: Option<Content>,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Sessions { writable: bool, entries: Vec<Entry> },
    Screen(Frame),
}

async fn exchange(
    input: &mut Async<ChildStdin>,
    output: &mut BufReader<Async<ChildStdout>>,
    request: &Value,
) -> io::Result<Reply> {
    let mut bytes = serde_json::to_vec(request)?;
    bytes.push(b'\n');
    input.write_all(&bytes).await?;
    bytes.clear();
    output
        .take(16 * 1024 * 1024)
        .read_until(b'\n', &mut bytes)
        .await?;
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

pub struct Device {
    connection: Option<(async_channel::Sender<Value>, Task<()>)>,
    content: Option<Content>,
    writable: bool,
    pending: bool,
    draft: Entity<Draft>,
    notice: Option<&'static str>,
}

impl Device {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            connection: None,
            content: None,
            writable: false,
            pending: false,
            draft: cx.new(|cx| {
                let mut draft = Draft::new(cx);
                draft.composer = Some(gladterm_plugin::Composer {
                    label: tr("Send text").into(),
                    placeholder: tr("Type one line, then press Enter separately.").into(),
                    rows: 1,
                    monospace: true,
                    side: false,
                });
                draft
            }),
            notice: None,
        }
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        let code = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        let code = code.trim();
        if !code.starts_with("gladterm://pair/")
            || code.len() > 2048
            || code.chars().any(char::is_whitespace)
        {
            self.notice =
                Some("Copy a fresh invitation from the other computer, then paste it here.");
            cx.notify();
            return;
        }
        let line = format!("{code}\n");
        let (sender, receiver) = async_channel::bounded(1);
        let task = cx.spawn(async move |this, cx| {
            let run = async {
                let mut client = Helper(
                    super::launcher()?
                        .arg("join")
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .spawn()?,
                );
                let mut input = Async::new(client.0.stdin.take().unwrap())?;
                let mut output = BufReader::new(Async::new(client.0.stdout.take().unwrap())?);
                input.write_all(line.as_bytes()).await?;
                drop(line);
                let mut request = json!({"op":"sessions"});
                let mut automatic = true;
                loop {
                    let reply = exchange(&mut input, &mut output, &request).await?;
                    let watching = this.update(cx, |device, cx| {
                        device.receive(&request, reply, automatic, cx);
                        matches!(device.content, Some(Content::Screen(_)))
                    })?;
                    // Fetch the echo before offering Enter with a fresh revision.
                    if matches!(request["op"].as_str(), Some("send" | "press")) {
                        request = json!({"op":"poll"});
                        automatic = false;
                        continue;
                    }
                    let delay = if watching { 500 } else { 12000 };
                    let next = future::or(async { receiver.recv().await.ok() }, async {
                        Timer::after(Duration::from_millis(delay)).await;
                        None
                    })
                    .await;
                    automatic = next.is_none();
                    request = next.unwrap_or_else(
                        || json!({"op": if watching { "poll" } else { "sessions" }}),
                    );
                }
            };
            let result: anyhow::Result<()> = run.await;
            if result.is_err() {
                let _ = this.update(cx, |device, cx| {
                    *device = Self::new(cx);
                    device.notice =
                        Some("Connection ended. Check the network and ask for a new invitation.");
                    cx.notify();
                });
            }
        });
        self.connection = Some((sender, task));
        self.notice = Some("Connecting…");
        cx.notify();
    }

    fn receive(&mut self, request: &Value, reply: Reply, automatic: bool, cx: &mut Context<Self>) {
        if !automatic {
            self.pending = matches!(request["op"].as_str(), Some("send" | "press"));
        }
        match reply {
            Reply::Rejected { .. } => {
                self.notice = Some(match request["op"].as_str() {
                    Some("claim") => "Release control on the host and try again.",
                    _ => "Review the latest screen before trying again.",
                });
                if request["op"] == "poll" {
                    self.content = None;
                }
            }
            Reply::Ok { result } => {
                if (!automatic && request["op"] != "poll") || self.content.is_none() {
                    self.notice = None;
                }
                if let Some(content) = result {
                    if let Content::Sessions { writable, .. } = &content {
                        self.writable = *writable;
                        self.draft
                            .update(cx, |draft, cx| draft.set_text(String::new(), cx));
                    }
                    self.content = Some(content);
                } else if automatic {
                    return;
                } else if request["op"] == "send" && request["text"] == self.draft.read(cx).text() {
                    self.draft
                        .update(cx, |draft, cx| draft.set_text(String::new(), cx));
                }
            }
        }
        cx.notify();
    }

    fn request(&mut self, mut request: Value, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let draft = self.draft.read(cx);
        if request["op"] == "send" {
            let text = draft.text();
            if draft.composing()
                || text.is_empty()
                || text.len() > 4095
                || text.chars().any(char::is_control)
            {
                self.notice = Some("Use one line of up to 4095 bytes without control characters.");
                cx.notify();
                return;
            }
            request["text"] = json!(text);
        } else if request["op"] == "press" && (!draft.text().is_empty() || draft.composing()) {
            self.notice = Some("Type one line, then press Enter separately.");
            cx.notify();
            return;
        }
        if let Some((sender, _)) = &self.connection {
            self.pending = sender.try_send(request).is_ok();
            cx.notify();
        }
    }
}

impl Render for Device {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let button = |label: &'static str, id: gpui::ElementId| {
            div()
                .id(id)
                .role(gpui::Role::Button)
                .aria_label(tr(label))
                .px_3()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .bg(rgb(ui.control))
                .hover(|s| s.bg(rgb(ui.hover)))
                .child(tr(label))
        };
        let action = |label: &'static str, request: Value| {
            let id = request["id"]
                .as_u64()
                .map_or_else(|| gpui::ElementId::from(label), |id| ("watch", id).into());
            button(label, id)
                .when(!self.pending, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| this.request(request.clone(), cx)))
                })
                .when(self.pending, |b| b.opacity(0.55))
        };
        let mut controls = div().flex().flex_wrap().gap_2();
        let mut body = div().flex().flex_col().gap_2();
        if self.connection.is_none() {
            controls = controls.child(
                button("Paste invitation and connect", "device-connect".into())
                    .on_click(cx.listener(|this, _, _, cx| this.connect(cx))),
            );
        } else {
            controls = controls.child(button("Disconnect", "device-disconnect".into()).on_click(
                cx.listener(|this, _, _, cx| {
                    *this = Self::new(cx);
                    cx.notify();
                }),
            ));
        }
        match &self.content {
            None => (),
            Some(Content::Sessions { entries, .. }) => {
                controls = controls.child(action("Refresh", json!({"op":"sessions"})));
                if entries.is_empty() {
                    body = body.child(tr("No sessions. Open a terminal on the host and refresh."));
                }
                for entry in entries {
                    let id = entry.id;
                    let title = msg("Session {}", &[&id]);
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(title)
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .child(entry.program.clone().unwrap_or_default()),
                            )
                            .child(
                                action("Watch", json!({"op":"watch","id":id}))
                                    .aria_description(msg("Session {}", &[&id])),
                            ),
                    );
                }
            }
            Some(Content::Screen(frame)) => {
                controls = controls.child(action("Sessions", json!({"op":"sessions"})));
                body = body.child(
                    div()
                        .id("device-screen")
                        .overflow_scroll()
                        .h(px(230.))
                        .bg(rgb(ui.control))
                        .p_2()
                        .font(crate::fonts::Face::Terminal.current(cx))
                        .text_size(crate::theme::terminal_text(cx))
                        .line_height(crate::theme::terminal_text(cx) + px(5.))
                        .whitespace_nowrap()
                        .child(frame.text.clone()),
                );
                if frame.controlled {
                    controls = controls.child(action("Release", json!({"op":"release"})));
                    if frame.offset > 0 {
                        controls = controls.child(action("Live", json!({"op":"live"})));
                    } else if frame.exit.is_none() {
                        let revision = frame.revision;
                        body = body.child(self.draft.clone()).child(
                            div()
                                .flex()
                                .gap_2()
                                .child(action(
                                    "Send text",
                                    json!({"op":"send","revision":revision}),
                                ))
                                .child(action(
                                    "Enter",
                                    json!({"op":"press","key":"enter","revision":revision}),
                                )),
                        );
                    }
                } else if self.writable && frame.exit.is_none() {
                    controls = controls.child(action("Take control", json!({"op":"claim"})));
                }
            }
        }
        if self.content.is_some() && !self.writable {
            controls = controls.child(tr("Read only"));
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(controls)
            .when_some(self.notice, |s, text| {
                s.child(div().text_color(rgb(ui.warning)).child(tr(text)))
            })
            .child(body)
    }
}
