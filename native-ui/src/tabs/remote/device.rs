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
use gpui::{
    App, ClickEvent, ClipboardItem, Context, Entity, KeyDownEvent, MouseButton, Render, Task,
    Window, div, prelude::*, px, rgb,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io,
    process::{ChildStdin, ChildStdout, Stdio},
    time::Duration,
};

/// The host says so while a terminal still works on its output.
const BUSY: &str = "This terminal is busy with its output. Try again.";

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

/// Input and a poll can answer null. An answer without a result must never look
/// like that, or a draft would count as sent.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Reply {
    Error(String),
    Result(Option<Content>),
}

impl Reply {
    fn read(op: &str, line: &[u8]) -> io::Result<Self> {
        let reply = serde_json::from_slice(line)?;
        let fits = match &reply {
            Self::Error(_) => true,
            Self::Result(None) => matches!(op, "poll" | "send" | "press"),
            Self::Result(Some(Content::Sessions { .. })) => op == "sessions",
            Self::Result(Some(Content::Screen(_))) => {
                matches!(op, "poll" | "watch" | "claim" | "release" | "live")
            }
        };
        fits.then_some(reply)
            .ok_or_else(|| io::ErrorKind::InvalidData.into())
    }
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
    Reply::read(request["op"].as_str().unwrap_or_default(), &bytes)
}

/// A line that the user typed for a session of the other computer before the
/// session or the connection ended.
#[derive(Debug, PartialEq)]
struct Line {
    /// Session numbers repeat on the next computer.
    connection: usize,
    session: u64,
    text: String,
    /// Whether it could have arrived there.
    uncertain: bool,
}

#[derive(Default)]
struct Unsent(Vec<Line>);

impl Unsent {
    fn keep(&mut self, line: Line) {
        if !line.text.is_empty() && !self.0.contains(&line) {
            self.0.push(line);
        }
    }
}

/// The screen and the text at the press of Send text or Enter, for the mouse and
/// for the keyboard. Both can be down at once.
#[derive(Default)]
struct Presses([Option<(u64, String)>; 2]);

impl Presses {
    fn start(&mut self, keyboard: bool, press: Option<(u64, String)>) {
        self.0[usize::from(keyboard)] = press;
    }

    /// The screen that a release answers. The host refuses an old one. There is
    /// none without a press of its own or after a change of the text.
    fn finish(&mut self, keyboard: bool, text: &str) -> Option<u64> {
        let (revision, pressed) = self.0[usize::from(keyboard)].take()?;
        (pressed == text).then_some(revision)
    }
}

pub struct Device {
    unsent: Unsent,
    /// Counts the connections of this page.
    number: usize,
    /// The session on the screen, or the last one.
    session: u64,
    connection: Option<(async_channel::Sender<Value>, Task<()>)>,
    content: Option<Content>,
    writable: bool,
    pending: bool,
    draft: Entity<Draft>,
    presses: Presses,
    /// The text of an input that the host has not answered, empty for a key.
    unconfirmed: Option<String>,
    notice: Option<&'static str>,
}

impl Device {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            unsent: Unsent::default(),
            number: 0,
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
            presses: Presses::default(),
            unconfirmed: None,
            notice: None,
        }
    }

    /// Disconnect. What was typed stays on screen.
    pub fn end(&mut self, notice: Option<&'static str>, cx: &mut Context<Self>) {
        let unconfirmed = self.unconfirmed.take();
        // A line of its own, as what was typed since has certainly not been sent.
        self.unsent
            .keep(self.line(unconfirmed.as_deref().unwrap_or_default(), true));
        self.notice = if unconfirmed.is_some() {
            Some(
                "Connection ended before the other computer confirmed your last input. Check the terminal there before you repeat it.",
            )
        } else {
            notice
        };
        self.set_aside(cx);
        self.connection = None;
        self.content = None;
        self.writable = false;
        self.pending = false;
        cx.notify();
    }

    /// Put a refused text back in front of what was typed since.
    fn take_back(&mut self, cx: &mut Context<Self>) {
        let text = self.unconfirmed.take().unwrap_or_default();
        if !text.is_empty() {
            self.draft
                .update(cx, |draft, cx| draft.set_text(text + draft.text(), cx));
        }
        // The session can have closed before this text had its turn.
        if !matches!(self.content, Some(Content::Screen(_))) {
            self.set_aside(cx);
        }
    }

    pub fn connected(&self) -> bool {
        self.connection.is_some()
    }

    pub fn joined(&self) -> bool {
        self.content.is_some()
    }

    pub fn unsent(&self, cx: &App) -> bool {
        let draft = self.draft.read(cx);
        let sending = self.unconfirmed.as_ref().is_some_and(|s| !s.is_empty());
        sending || !self.unsent.0.is_empty() || !draft.text().is_empty() || draft.composing()
    }

    pub fn typed<'a>(&self, cx: &'a App) -> &'a str {
        self.draft.read(cx).text()
    }

    fn line(&self, text: &str, uncertain: bool) -> Line {
        Line {
            connection: self.number,
            session: self.session,
            text: text.to_owned(),
            uncertain,
        }
    }

    /// A line belongs to its session. Never leave it in the field for another one.
    fn set_aside(&mut self, cx: &mut Context<Self>) {
        self.unsent
            .keep(self.line(self.draft.read(cx).text(), false));
        self.draft
            .update(cx, |draft, cx| draft.set_text(String::new(), cx));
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
                    let closed = request["op"] == "poll" && matches!(reply, Reply::Error(_));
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
                    device.end(
                        Some("Connection ended. Check the network and ask for a new invitation."),
                        cx,
                    );
                });
            }
        });
        self.number += 1;
        self.connection = Some((sender, task));
        self.notice = Some("Connecting…");
        cx.notify();
    }

    fn receive(&mut self, request: &Value, reply: Reply, automatic: bool, cx: &mut Context<Self>) {
        // An input can wait for its turn while the answer to a poll arrives.
        let input = matches!(request["op"].as_str(), Some("send" | "press"));
        if !automatic {
            self.pending = input;
        }
        if input && matches!(reply, Reply::Result(_)) {
            self.unconfirmed = None;
        } else if input {
            self.take_back(cx);
        }
        match reply {
            Reply::Error(reason) => {
                self.notice = Some(match request["op"].as_str() {
                    _ if reason == BUSY => BUSY,
                    Some("claim") => "Release control on the host and try again.",
                    Some("poll") => "Session closed",
                    _ => "Review the latest screen before trying again.",
                });
            }
            Reply::Result(result) => {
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
        let input = match request["op"].as_str() {
            Some("send") => Some(draft.text().to_owned()),
            Some("press") => Some(String::new()),
            _ => None,
        };
        if let Some((sender, _)) = &self.connection
            && sender.try_send(request).is_ok()
        {
            self.pending = true;
            self.unconfirmed = input;
            // What is typed from now on is the next draft.
            if self
                .unconfirmed
                .as_ref()
                .is_some_and(|text| !text.is_empty())
            {
                self.draft
                    .update(cx, |draft, cx| draft.set_text(String::new(), cx));
            }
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
        // The button stays the same, so that it keeps the keyboard on a busy screen.
        let input = |label: &'static str, request: Value, revision: u64| {
            button(label, label.into())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        let press = (revision, this.typed(cx).to_owned());
                        this.presses.start(false, Some(press));
                    }),
                )
                .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                    let k = &e.keystroke;
                    let presses = matches!(k.key.as_str(), "enter" | "space");
                    if !e.is_held {
                        let press = (presses && !k.modifiers.modified())
                            .then(|| (revision, this.typed(cx).to_owned()));
                        this.presses.start(true, press);
                    }
                }))
                .when(!self.pending, |b| {
                    b.on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                        let keyboard = matches!(e, ClickEvent::Keyboard(_));
                        let text = this.typed(cx).to_owned();
                        let Some(revision) = this.presses.finish(keyboard, &text) else {
                            this.notice = Some("Review the latest screen before trying again.");
                            cx.notify();
                            return;
                        };
                        let mut request = request.clone();
                        request["revision"] = revision.into();
                        this.request(request, cx);
                    }))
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
                    .on_click(cx.listener(|this, _, _, cx| this.end(None, cx))),
            );
        }
        for (i, line) in self.unsent.0.iter().enumerate() {
            let text = line.text.clone();
            let mut title = crate::tabs::session_title(line.session);
            if line.connection != self.number {
                title = msg("Connection {}   ·   {}", &[&line.connection, &title]);
            }
            let state = if line.uncertain {
                msg("Delivery unknown   ·   {}", &[&title])
            } else {
                msg("Not sent   ·   {}", &[&title])
            };
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(state)
                    .child(div().flex_1().min_w_0().truncate().child(text.clone()))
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
                            .on_click(crate::button::once(cx.listener(move |this, _, _, cx| {
                                this.unsent.0.remove(i);
                                cx.notify();
                            }))),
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
                            .id(("session", id))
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
                                .child(input("Send text", json!({"op":"send"}), revision))
                                .child(input(
                                    "Enter",
                                    json!({"op":"press","key":"enter"}),
                                    revision,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_answer_to_a_request_confirms_it() {
        let read = |op, line: &str| Reply::read(op, line.as_bytes());
        let screen =
            r#"{"result":{"revision":1,"text":"$","controlled":true,"offset":0,"exit":null}}"#;
        let sessions = r#"{"result":{"writable":true,"entries":[]}}"#;
        for op in ["send", "press", "poll"] {
            assert!(matches!(
                read(op, r#"{"result":null}"#),
                Ok(Reply::Result(None))
            ));
        }
        for (op, line) in [("poll", screen), ("claim", screen), ("sessions", sessions)] {
            assert!(matches!(read(op, line), Ok(Reply::Result(Some(_)))));
        }
        assert!(matches!(
            read("send", r#"{"error":"no"}"#),
            Ok(Reply::Error(_))
        ));
        for line in ["", "{}", "null", r#"{"ok":true}"#, screen, sessions] {
            assert!(read("send", line).is_err(), "{line}");
        }
        assert!(read("sessions", r#"{"result":null}"#).is_err());
        assert!(read("poll", sessions).is_err());
    }

    #[test]
    fn a_release_answers_only_the_screen_of_its_own_press() {
        let press = |revision, text: &str| Some((revision, text.to_owned()));
        let mut presses = Presses::default();
        presses.start(false, press(4, ""));
        presses.start(true, press(4, ""));
        assert_eq!(presses.finish(true, ""), Some(4));
        // The mouse is still down while the next prompt appears.
        assert_eq!(presses.finish(false, ""), Some(4));
        assert_eq!(presses.finish(false, ""), None);
        presses.start(false, press(5, "\u{e9}"));
        assert_eq!(presses.finish(false, "e\u{301}"), None);
        presses.start(true, press(5, "a"));
        presses.start(true, None);
        assert_eq!(presses.finish(true, "a"), None);
    }

    #[test]
    fn a_line_stays_with_its_session_until_the_user_discards_it() {
        let line = |connection, session, text: &str, uncertain| Line {
            connection,
            session,
            text: text.to_owned(),
            uncertain,
        };
        let mut unsent = Unsent::default();
        unsent.keep(line(1, 3, "make", false));
        unsent.keep(line(1, 3, "", false));
        unsent.keep(line(1, 4, "make", true));
        unsent.keep(line(1, 3, "make", false));
        // The same number and text on the next computer is another line.
        unsent.keep(line(2, 3, "make", false));
        assert_eq!(
            unsent.0,
            [
                line(1, 3, "make", false),
                line(1, 4, "make", true),
                line(2, 3, "make", false)
            ]
        );
    }
}
