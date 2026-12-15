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
    fn prompt_blocker(self, frame: &Frame) -> Option<&'static str> {
        match self {
            Self::Claude if claude_prompt(frame).is_some() => None,
            Self::Codex if codex_prompt(frame) => None,
            // A service that discards SGR 2 merges the placeholder with the
            // leading space. Text typed by the user can look identical.
            Self::Codex if merged_hint(frame) => {
                Some("F6: check draft. If empty, update and restart gladtermd.")
            }
            Self::Codex => Some("F6: check that the Codex input is empty."),
            Self::Claude => Some("F6: check that the Claude input is empty."),
        }
    }

    // The transcript comes from structured events. Repainting the hidden
    // raw transcript is unnecessary unless the composer or status changed.
    pub fn same_surface(self, a: &Frame, b: &Frame) -> bool {
        self.prompt_blocker(a) == self.prompt_blocker(b)
            && status_lines(a, self).eq(status_lines(b, self))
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

fn merged_hint(f: &Frame) -> bool {
    let Some((2, row)) = f.cursor else {
        return false;
    };
    prompt_row(f, Harness::Codex) == Some(row)
        && matches!(&*f.lines[row], [_, text] if text.1.trim_end() == " Ask Codex to do anything")
}

// Codex paints its placeholder with SGR 2. The same text typed by the
// user with Home pressed is otherwise indistinguishable. Require both the
// dim run and a single-line input area before allowing Return.
fn codex_prompt(f: &Frame) -> bool {
    if !f.mode("alt") || !f.mode("bracketed") {
        return false;
    }
    let Some((2, row)) = f.cursor else {
        return false;
    };
    if row == 0 || row + 1 >= f.lines.len() || prompt_row(f, Harness::Codex) != Some(row) {
        return false;
    }
    let [arrow, space, hint, rest @ ..] = &*f.lines[row] else {
        return false;
    };
    let blank = |r: &crate::wire::Run| r.3 == arrow.3 && r.1.trim_matches(' ').is_empty();
    arrow.0 == 0
        && arrow.1 == "›"
        && arrow.4 & 1 != 0
        && space.0 == 1
        && space.1 == " "
        && hint.0 == 2
        && hint.4 & 16 != 0
        && hint.3 == arrow.3
        && !hint.1.trim().is_empty()
        && rest.iter().all(blank)
        && [row - 1, row + 1].into_iter().all(|i| {
            let line = &f.lines[i];
            // With NO_COLOR, Codex uses the default background. The service
            // trims a whole row of unstyled spaces down to zero runs.
            if line.is_empty() {
                return arrow.3 == 0x10151e;
            }
            line.first().is_some_and(|r| r.0 == 0)
                && line.last().is_some_and(|r| r.0 + r.5 == f.cols)
                && line.iter().all(blank)
        })
        && !(row - 1..=row + 1).any(|i| f.wraps.binary_search(&i).is_ok())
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
            text.is_empty()
                || (line[2..].iter().all(|run| run.4 & 16 != 0)
                    && text.starts_with("Try \"")
                    && text.ends_with('"'))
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
    pub starting: Option<Task<()>>,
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
            open_when_ready: true,
            state: Conversation::default(),
            sending: false,
            starting: None,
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
    pub(crate) fn auto_chat(&self, frame: &Frame, cx: &App) -> bool {
        matches!(self.mode, Mode::Terminal)
            && self.active
            && self
                .chat
                .as_ref()
                .is_some_and(|c| c.open_when_ready && c.harness.prompt_blocker(frame).is_none())
            && !self.composing(cx)
            && !self.observe
            && !self.view.watching()
            && self.plugins.as_ref().is_some_and(|s| s.plugin == "events")
    }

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
        // On startup Codex can show a valid prompt while still redrawing
        // its welcome screen. Wait for one quiet interval before showing
        // Send as ready. This task never queues or retries an input.
        if chat.harness == Harness::Codex && !chat.state.idle && state.idle && state.prompts == 0 {
            let mut seq = self.frame.seq;
            chat.starting = Some(cx.spawn(async move |this, cx| {
                loop {
                    async_io::Timer::after(std::time::Duration::from_millis(180)).await;
                    let waiting = this.update(cx, |this, cx| {
                        if this.in_chat() && this.frame.seq != seq {
                            seq = this.frame.seq;
                            return true;
                        }
                        this.chat.as_mut().unwrap().starting = None;
                        cx.notify();
                        false
                    });
                    if !matches!(waiting, Ok(true)) {
                        break;
                    }
                }
            }));
        } else if !state.idle || state.prompts > 0 {
            chat.starting = None;
        }
        chat.state = state;
        chat.populate(doc);
        self.finish_send(cx);
    }

    fn finish_send(&mut self, cx: &mut Context<Self>) {
        let chat = self.chat.as_mut().unwrap();
        if chat.sending
            && chat.pending.is_none()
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
            && self.reader.editing(window, cx)
            && !self.composing(cx)
    }

    pub(crate) fn send_blocker(&self) -> Option<&'static str> {
        let (
            Some(chat),
            Mode::Reader(Projection::Events {
                target,
                review,
                checking,
                ..
            }),
        ) = (&self.chat, &self.mode)
        else {
            return Some("Open Chat to send a message.");
        };
        if self.frame.exit.is_some() {
            Some("Session ended. Open a new tab.")
        } else if chat.state.permission {
            Some("F6: review the permission request.")
        } else if chat.starting.is_some() {
            Some("Wait for Codex to finish starting, then press Send.")
        } else if checking.is_some() {
            Some("Checking the draft…")
        } else if chat.sending {
            Some("Waiting for submission. Check F6 before retrying.")
        } else if target
            .as_ref()
            .is_none_or(|t| t.program != chat.harness.program())
        {
            Some("F6: check the foreground app, then reload with F5.")
        } else if !chat.state.idle || review.is_none() {
            Some("Waiting for the app. Check its status with F6.")
        } else if self.event_draft() != Some(true) {
            Some("Ctrl Shift E: open the composer.")
        } else {
            chat.harness.prompt_blocker(&self.frame)
        }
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
        if let Some(reason) = self.send_blocker() {
            return self.status(reason, cx);
        }
        if text.trim_start().starts_with(['!', '/']) {
            return self.status("Use F6 to run commands in the original terminal.", cx);
        }
        if let Err(e) = reader::check_paste(&text, true) {
            return self.status(e, cx);
        }
        if let Mode::Reader(Projection::Events {
            filter: Some(filter),
            checking,
            review: Some(revision),
            ..
        }) = &mut self.mode
        {
            let rx = match filter.check(text.clone()) {
                Ok(rx) => rx,
                Err(e) => return self.status(e, cx),
            };
            let seq = self.frame.seq;
            let expected = *revision;
            *checking = Some(cx.spawn_in(window, async move |this, cx| {
                let result = rx.recv().await;
                let _ = this.update_in(cx, |this, w, cx| {
                    let Mode::Reader(Projection::Events {
                        checking, review, ..
                    }) = &mut this.mode
                    else {
                        return;
                    };
                    *checking = None;
                    cx.notify();
                    if *review != Some(expected)
                        || seq != this.frame.seq
                        || this.send_blocker().is_some()
                        || !this.active
                        || !w.is_window_active()
                        || this.handoff.is_some()
                        || this.reader.editable_text(cx) != Ok(&text)
                    {
                        return this.status(
                            "Draft or session changed. Check the message and send again.",
                            cx,
                        );
                    }
                    match result {
                        Err(_) => {
                            this.status("Hook stopped. Reload Chat with F5. Nothing sent.", cx)
                        }
                        Ok(Err(reason)) => this.status(format!("Not sent   ·   {reason}"), cx),
                        Ok(Ok(new)) if new != text => {
                            if let Err(e) = reader::check_paste(&new, true) {
                                return this.status(format!("Hook result not sent   ·   {e}"), cx);
                            }
                            if this.reader.transformed(&text, new, cx) {
                                this.status(
                                    "Hook edited your draft. Review it and press Send again.",
                                    cx,
                                );
                            }
                        }
                        Ok(Ok(_)) => this.write_message(text, w, cx),
                    }
                });
            }));
            return self.status("Checking message…", cx);
        }
        self.write_message(text, window, cx);
    }

    fn write_message(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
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
                        chat.pending = None;
                        chat.sent.push_back((index, text));
                        if chat.sent.len() > 32 {
                            chat.sent.pop_front();
                        }
                        this.finish_send(cx);
                    }
                    Ok(Err(reason)) => {
                        chat.pending = None;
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
            "Waiting for the original app   ·   F6 to check the original prompt",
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
    fn codex_default_background_trims_blanks_but_still_requires_dim() {
        let mut f = idle();
        f.cols = 100;
        f.modes.push("alt".into());
        f.lines[0] = vec![].into();
        f.lines[2] = vec![].into();
        let run =
            |x, t: &str, style| Run(x, t.into(), 0xd9e2ef, 0x10151e, style, t.chars().count());
        let arrow = run(0, "›", 1);
        f.lines[1] = vec![
            arrow.clone(),
            run(1, " ", 0),
            run(2, "Ask Codex to do anything", 16),
        ]
        .into();
        assert_eq!(Harness::Codex.prompt_blocker(&f), None);
        let mut merged = f.clone();
        merged.lines[1] = vec![arrow, run(1, " Ask Codex to do anything    ", 0)].into();
        assert!(
            Harness::Codex
                .prompt_blocker(&merged)
                .unwrap()
                .contains("gladtermd")
        );
        assert!(!Harness::Codex.same_surface(&f, &merged));
        f.lines[2] = vec![run(0, "another line", 0)].into();
        assert!(Harness::Codex.prompt_blocker(&f).is_some());
        assert!(!Harness::Codex.same_surface(&f, &merged));
    }

    #[test]
    fn same_codex_text_without_dim_is_a_real_draft() {
        let mut f = idle();
        f.modes.push("alt".into());
        let blank = vec![Run(0, "          ".into(), 1, 0, 0, 10)];
        f.lines[0] = blank.clone().into();
        f.lines[2] = blank.into();
        f.lines[1] = vec![
            Run(0, "›".into(), 1, 0, 1, 1),
            Run(1, " ".into(), 1, 0, 0, 1),
            Run(2, "提问".into(), 1, 0, 16, 4),
        ]
        .into();
        assert!(codex_prompt(&f));
        let mut changed = f.clone();
        std::sync::Arc::make_mut(&mut changed.lines[1])[2].4 = 0;
        assert!(!codex_prompt(&changed));
        assert!(!Harness::Codex.same_surface(&f, &changed));
        let mut edited = f.clone();
        edited.lines[2] = edited.lines[1].clone();
        assert!(!codex_prompt(&edited));
        let mut status = f.clone();
        status.lines[3] = vec![].into();
        assert!(!Harness::Codex.same_surface(&f, &status));
        f.lines.insert(0, vec![].into());
        f.cursor = Some((2, 2));
        let mut transcript = f.clone();
        transcript.lines[0] = status.lines[1].clone();
        assert!(Harness::Codex.same_surface(&f, &transcript));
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
