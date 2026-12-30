//! One invitation opens one restricted viewer. The host owns the terminal grid.
use super::Helper;
use crate::{
    chat_view::Draft,
    i18n::{msg, tr},
    platform::process::{Pipe, pipe},
    theme::Theme,
};
use async_io::Timer;
use futures_lite::{
    future,
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
};
use gpui::{App, ClipboardItem, Context, Entity, Render, Task, Window, div, prelude::*, px, rgb};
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
    input: &mut Pipe<ChildStdin>,
    output: &mut BufReader<Pipe<ChildStdout>>,
    request: &Value,
) -> io::Result<Reply> {
    let mut bytes = serde_json::to_vec(request)?;
    bytes.push(b'\n');
    input.write_all(&bytes).await?;
    input.flush().await?;
    bytes.clear();
    output
        .take(16 * 1024 * 1024)
        .read_until(b'\n', &mut bytes)
        .await?;
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

/// Lines that the user typed for a session of the other computer before the
/// session or the connection ended.
#[derive(Default)]
struct Unsent(Vec<(u64, String)>);

impl Unsent {
    fn keep(&mut self, session: u64, text: &str) {
        let line = (session, text.to_owned());
        if !text.is_empty() && !self.0.contains(&line) {
            self.0.push(line);
        }
    }
}

pub struct Device {
    unsent: Unsent,
    /// The session on the screen, or the last one.
    session: u64,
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
            unsent: Unsent::default(),
            session: 0,
            connection: None,
            content: None,
            writable: false,
            pending: false,
            draft: cx.new(|cx| {
                let mut field = Draft::terminal_field(
                    tr("Send text"),
                    tr("Type one line, then press Enter separately."),
                    cx,
                );
                field.focus = field.focus.tab_stop(true);
                field
            }),
            notice: None,
        }
    }

    pub fn joined(&self) -> bool {
        self.content.is_some()
    }

    pub fn unsent(&self, cx: &App) -> bool {
        let draft = self.draft.read(cx);
        !self.unsent.0.is_empty() || !draft.text().is_empty() || draft.composing()
    }

    /// A line belongs to its session. Never leave it in the field for another one.
    fn set_aside(&mut self, cx: &mut Context<Self>) {
        self.unsent.keep(self.session, self.draft.read(cx).text());
        self.draft
            .update(cx, |draft, cx| draft.set_text(String::new(), cx));
    }

    fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.set_aside(cx);
        let unsent = std::mem::take(&mut self.unsent);
        *self = Self {
            unsent,
            ..Self::new(cx)
        };
        cx.notify();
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
                let mut input = pipe(client.0.stdin.take().unwrap())?;
                let mut output = BufReader::new(pipe(client.0.stdout.take().unwrap())?);
                input.write_all(line.as_bytes()).await?;
                input.flush().await?;
                drop(line);
                let mut request = json!({"op":"sessions"});
                let mut automatic = true;
                loop {
                    let reply = exchange(&mut input, &mut output, &request).await?;
                    // The host refuses a poll only when the session is gone.
                    let closed = request["op"] == "poll" && matches!(reply, Reply::Rejected { .. });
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
                    if closed {
                        request = json!({"op":"sessions"});
                        automatic = true;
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
                    device.disconnect(cx);
                    device.notice =
                        Some("Connection ended. Check the network and ask for a new invitation.");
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
                    Some("poll") => "Session closed",
                    _ => "Review the latest screen before trying again.",
                });
            }
            Reply::Ok { result } => {
                if (!automatic && request["op"] != "poll") || self.content.is_none() {
                    self.notice = None;
                }
                if let Some(content) = result {
                    if let Content::Sessions { writable, .. } = &content {
                        self.writable = *writable;
                        self.set_aside(cx);
                    } else if let Some(id) = request["id"].as_u64() {
                        self.session = id;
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
            crate::button::stop(crate::button::button(id, tr(label)), cx)
                .px_3()
                .py_1()
                .rounded_md()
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
                .when(self.pending, |b| crate::button::disabled(b).opacity(0.55))
        };
        let mut controls = div().flex().flex_wrap().gap_2();
        let mut body = div().flex().flex_col().gap_2();
        if self.connection.is_none() {
            controls = controls.child(
                button("Paste invitation and connect", "device-connect".into())
                    .on_click(cx.listener(|this, _, _, cx| this.connect(cx))),
            );
        } else {
            controls = controls.child(
                button("Disconnect", "device-disconnect".into())
                    .on_click(cx.listener(|this, _, _, cx| this.disconnect(cx))),
            );
        }
        for (i, (session, line)) in self.unsent.0.iter().enumerate() {
            let text = line.clone();
            let title = crate::tabs::session_title(*session);
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(msg("Not sent   ·   {}", &[&title]))
                    .child(div().flex_1().min_w_0().truncate().child(line.clone()))
                    .child(
                        button("Copy", ("copy-unsent", i).into())
                            .aria_description(title.clone())
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                            }),
                    )
                    .child(
                        button("Discard", ("discard-unsent", i).into())
                            .aria_description(title)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.unsent.0.remove(i);
                                cx.notify();
                            })),
                    ),
            );
        }
        match &self.content {
            None => (),
            Some(Content::Sessions { entries, .. }) => {
                controls = controls.child(action("Refresh", json!({"op":"sessions"})));
                if entries.is_empty() {
                    body = body.child(crate::speech::text(tr(
                        "No sessions. Open a terminal on the host and refresh.",
                    )));
                }
                for entry in entries {
                    let id = entry.id;
                    let title = crate::tabs::session_title(id);
                    body = body.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(crate::speech::text(title))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .child(entry.program.clone().unwrap_or_default()),
                            )
                            .child(
                                action("Watch", json!({"op":"watch","id":id}))
                                    .aria_description(crate::tabs::session_title(id)),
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
                        .child(crate::speech::text(frame.text.clone())),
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
            controls = controls.child(crate::speech::text(tr("Read only")));
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(controls)
            .when_some(self.notice, |s, text| {
                s.child(
                    div()
                        .text_color(rgb(ui.warning))
                        .child(crate::speech::news(tr(text))),
                )
            })
            .child(body)
    }
}

#[test]
fn a_line_stays_with_its_session_until_the_user_discards_it() {
    let mut unsent = Unsent::default();
    unsent.keep(3, "make");
    unsent.keep(3, "");
    unsent.keep(4, "make");
    unsent.keep(3, "make");
    assert_eq!(unsent.0, [(3, "make".to_owned()), (4, "make".to_owned())]);
}
