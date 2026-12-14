//! A managed tab owns the composer and its local sent text. The adapter owns
//! the event stream and the original program still owns every dialog.
use crate::{Client, Frame, Mode, Projection, reader, worker::Conversation};
use gladterm_plugin::{Composer, Screen};
use gpui::{App, Context, Task, Window};
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Harness {
    Claude,
    Codex,
}

impl Harness {
    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
        }
    }
}

// Bind to the last framed prompt, never to an arbitrary row number. Scrolling
// away from live output disqualifies both the status extraction and input.
fn prompt_row(f: &Frame, h: Harness) -> Option<usize> {
    if f.exit.is_some() || f.offset != 0 {
        return None;
    }
    if h == Harness::Codex {
        let (_, row) = f.cursor?;
        return f.lines.get(row)?.first()?.1.starts_with('›').then_some(row);
    }
    let divider = |row: usize| {
        let line = &f.lines[row];
        line.first().is_some_and(|r| r.0 == 0)
            && line.last().is_some_and(|r| r.0 + r.5 == f.cols)
            && line.iter().all(|r| r.1.chars().all(|ch| ch == '─'))
    };
    (1..f.lines.len().saturating_sub(1)).rev().find(|&y| {
        let line = &f.lines[y];
        line.first().is_some_and(|r| r.0 == 0 && r.1 == "❯")
            && line.get(1).is_some_and(|r| r.0 == 1 && r.1 == "\u{a0}")
            && divider(y - 1)
            && divider(y + 1)
            && f.wraps.binary_search(&y).is_err()
    })
}

// Claude Code 2.1.346 draws either a real caret or an inverse blank block.
// A process check, session events and the guarded PTY write are also required.
pub(crate) fn claude_prompt(f: &Frame) -> Option<usize> {
    if !f.mode("bracketed") {
        return None;
    }
    let y = prompt_row(f, Harness::Claude)?;
    let line = &f.lines[y];
    let empty = match f.cursor {
        Some((2, row)) if row == y => {
            let text: String = line[2..].iter().map(|r| r.1.as_str()).collect();
            text.is_empty() || (text.starts_with("Try \"") && text.ends_with('"'))
        }
        None => {
            line.len() == 3
                && line[2].0 == 2
                && line[2].1 == " "
                && line[2].2 == line[0].3
                && line[2].3 == line[0].2
        }
        _ => false,
    };
    empty.then_some(y)
}

pub(crate) fn status_lines(f: &Frame, h: Harness) -> impl Iterator<Item = &[crate::wire::Run]> {
    let start = prompt_row(f, h).map_or(f.lines.len(), |y| {
        y + if h == Harness::Claude { 2 } else { 1 }
    });
    f.lines[start..]
        .iter()
        .take(5)
        .map(|row| row.as_ref())
        .filter(|row| row.iter().any(|r| !r.1.trim().is_empty()))
}

pub(crate) struct Chat {
    pub harness: Harness,
    pub open_when_ready: bool,
    pub state: Conversation,
    pub sending: bool,
    // Messages are tied to the index in this tab's append-only, session-bound
    // stream. No user text is written to the event file.
    sent: VecDeque<(usize, String)>,
    pending: Option<Task<()>>,
}
impl Chat {
    pub fn new(name: &str) -> Option<Self> {
        let harness = match name {
            "claude" => Harness::Claude,
            "codex" => Harness::Codex,
            _ => return None,
        };
        Some(Self {
            harness,
            open_when_ready: harness == Harness::Claude,
            state: Conversation::default(),
            sending: false,
            sent: VecDeque::new(),
            pending: None,
        })
    }
    pub fn open(&mut self) -> Composer {
        self.open_when_ready = false;
        Composer {
            label: "Message".into(),
            placeholder: format!("Message {}…", self.harness.title()),
            rows: 2,
            monospace: false,
            side: false,
        }
    }
    fn populate(&self, doc: &mut Screen) {
        for section in &doc.sections {
            if let Some(i) = section
                .id
                .strip_prefix("user-")
                .and_then(|s| s.parse::<usize>().ok())
                && let Some((_, text)) = self.sent.iter().find(|(n, _)| *n == i)
            {
                doc.blocks[section.start].text.clone_from(text);
            }
        }
    }
}

impl Client {
    pub(crate) fn in_chat(&self) -> bool {
        self.chat.is_some() && matches!(self.mode, Mode::Reader(Projection::Events { .. }))
    }

    pub(crate) fn receive_chat(
        &mut self,
        state: Conversation,
        doc: &mut Screen,
        cx: &mut Context<Self>,
    ) {
        let chat = self.chat.as_mut().unwrap();
        chat.state = state;
        chat.populate(doc);
        self.finish_send(cx);
    }

    fn finish_send(&mut self, cx: &mut Context<Self>) {
        let chat = self.chat.as_mut().unwrap();
        if chat.sending
            && let Some((n, text)) = chat.sent.back()
            && chat.state.prompts > *n
        {
            chat.sending = false;
            if self.reader.editable_text(cx) == Ok(text.as_str()) {
                let _ = self.reader.remember(cx);
                self.reader.transformed(text, String::new(), cx);
            }
            self.status("Sent   ·   F6   Original terminal", cx);
        }
    }

    pub(crate) fn enter_submits(&self, window: &Window, cx: &App) -> bool {
        self.in_chat()
            && self.handoff.is_none()
            && self.ime_check.is_none()
            && self.chat.as_ref().unwrap().harness == Harness::Claude
            && self.reader.editing(window, cx)
            && !self.composing(cx)
    }

    pub(crate) fn can_send(&self) -> bool {
        let Mode::Reader(Projection::Events {
            target: Some(target),
            review: Some(_),
            ..
        }) = &self.mode
        else {
            return false;
        };
        self.chat.as_ref().is_some_and(|c| {
            c.harness == Harness::Claude && c.state.idle && !c.state.permission && !c.sending
        }) && target.program == "claude"
            && self.event_draft() == Some(true)
            && claude_prompt(&self.frame).is_some()
    }

    pub(crate) fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active || self.handoff.is_some() || !window.is_window_active() {
            return;
        }
        let text = match self.reader.editable_text(cx) {
            Ok(s) if s.trim().is_empty() => return self.status("Write a message first.", cx),
            Ok(s) => s.to_owned(),
            Err(e) => return self.status(e, cx),
        };
        if !self.can_send() {
            return self.status(
                "Send paused. Press F6 to check Claude and the original prompt.",
                cx,
            );
        }
        if text.trim_start().starts_with(['!', '/']) {
            return self.status("Use F6 to run commands in the original terminal.", cx);
        }
        if let Err(e) = reader::check_paste(&text, true) {
            return self.status(e, cx);
        }
        let Mode::Reader(Projection::Events {
            target,
            review: Some(revision),
            ..
        }) = &self.mode
        else {
            return;
        };
        if !revision.matches(&self.feed.as_ref().unwrap().path) {
            return self.status(
                "Conversation changed. Check the latest message before sending.",
                cx,
            );
        }
        // One guarded write. Never enqueue a delayed Return which could land
        // in a later dialog, and never retry on a lost acknowledgement.
        let data = format!("\x1b[200~{text}\x1b[201~\r").into_bytes();
        let rx = match self.view.guarded(data, self.frame.seq, target.clone()) {
            Ok(rx) => rx,
            Err(e) => return self.status(e, cx),
        };
        let chat = self.chat.as_mut().unwrap();
        let index = chat.state.prompts;
        chat.sending = true;
        chat.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let received = rx.recv().await;
            let _ = this.update_in(cx, |this, _, cx| {
                let chat = this.chat.as_mut().unwrap();
                match received {
                    Ok(Ok(_)) => {
                        chat.sent.push_back((index, text));
                        if chat.sent.len() > 32 {
                            chat.sent.pop_front();
                        }
                        this.finish_send(cx);
                    }
                    Ok(Err(reason)) => {
                        chat.sending = false;
                        this.status(reason, cx);
                    }
                    Err(_) => this.status(
                        "Delivery unknown. Check the terminal before continuing.",
                        cx,
                    ),
                }
                cx.notify();
            });
        }));
        self.status(
            "Waiting for Claude Code   ·   F6 to check the original prompt",
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::Run;
    fn idle() -> Frame {
        let run = |x, t: &str| Run(x, t.into(), 0xffeeee, 0x111111, 0, t.chars().count());
        Frame {
            seq: 5,
            cols: 10,
            rows: 4,
            offset: 0,
            history: 0,
            cursor: Some((2, 1)),
            modes: vec!["bracketed".into()],
            exit: None,
            wraps: vec![],
            lines: vec![
                vec![run(0, "──────────")].into(),
                vec![run(0, "❯"), run(1, "\u{a0}")].into(),
                vec![run(0, "──────────")].into(),
                vec![run(0, "   model")].into(),
            ],
        }
    }
    #[test]
    fn only_a_live_empty_claude_prompt_can_send() {
        let f = idle();
        assert_eq!(claude_prompt(&f), Some(1));
        assert_eq!(
            status_lines(&f, Harness::Claude).next().unwrap()[0]
                .1
                .trim(),
            "model"
        );
        let mut edited = f.clone();
        let mut line = edited.lines[1].to_vec();
        line.push(Run(2, "text".into(), 0, 1, 0, 4));
        edited.lines[1] = line.into();
        assert_eq!(claude_prompt(&edited), None);
        for mutate in [
            |f: &mut Frame| f.cursor = None,
            |f: &mut Frame| f.cursor = Some((4, 1)),
            |f: &mut Frame| f.offset = 1,
            |f: &mut Frame| f.modes.clear(),
            |f: &mut Frame| f.exit = Some("Exited".into()),
            |f: &mut Frame| f.lines[2] = vec![].into(),
            |f: &mut Frame| f.wraps.push(1),
        ] {
            let mut changed = f.clone();
            mutate(&mut changed);
            assert!(claude_prompt(&changed).is_none());
        }
    }
}
