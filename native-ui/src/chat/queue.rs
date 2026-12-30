//! Claude emits a submission as soon as it queues a busy follow-up. Editing
//! the queue in Terminal doesn't undo that hook or change its ordinal.
use super::{Chat, Client, Context, Conversation, Detector, Duration, Harness};
use crate::{
    platform::transcript::{QueueBookmark, QueueResult},
    wire::Frame,
};

pub(super) struct Sent {
    pub index: usize,
    pub text: String,
    pub links: Vec<gladterm_plugin::Link>,
    pub bookmark: Option<QueueBookmark>,
    pub withdrawn: bool,
    /// How many notices there were when it was sent.
    pub notices: usize,
    /// It opened the conversation.
    pub opens: bool,
}

pub(crate) struct Scan(Vec<(usize, QueueBookmark, String)>);

impl Chat {
    pub(crate) fn queue_scan(&self, next: Conversation, initial: bool) -> Option<Scan> {
        if !initial && next.prompts == self.state.prompts && (!next.idle || self.state.idle) {
            return None;
        }
        let items: Vec<_> = self
            .sent
            .iter()
            .filter_map(|s| Some((s.index, s.bookmark.clone()?, s.text.clone())))
            .collect();
        (!items.is_empty()).then_some(Scan(items))
    }
}

impl Scan {
    pub fn check(self) -> impl FnOnce(&mut Chat) {
        let changes: Vec<_> = self
            .0
            .into_iter()
            .filter_map(|(index, mark, text)| {
                let result = mark.check(&text);
                (result != QueueResult::Waiting).then_some((index, mark, result))
            })
            .collect();
        move |chat| {
            for (index, mark, result) in changes {
                if let Some(sent) = chat.sent.iter_mut().find(|s| s.index == index)
                    && sent.bookmark.as_ref() == Some(&mark)
                {
                    sent.bookmark = None;
                    sent.withdrawn = result == QueueResult::Withdrawn;
                }
            }
        }
    }
}

/// The first line of each message that Codex lists above its prompt, because it
/// waits for the next tool call or for the end of the turn. A dialog or another
/// view hides the list. Then nobody can tell.
fn codex_queue(f: &Frame) -> Option<Vec<String>> {
    let end = super::codex_input_row(f)?;
    let mut found = Vec::new();
    let mut group = Vec::new();
    for row in super::rows(f).take(end).collect::<Vec<_>>().iter().rev() {
        if let Some(text) = row.strip_prefix("↳ ") {
            group.push(text.to_owned());
        } else if row.starts_with("• ") {
            if row.starts_with("• Messages to be submitted")
                || row.starts_with("• Queued follow-up")
            {
                found.append(&mut group);
            }
            group.clear();
        }
    }
    Some(found)
}

impl Chat {
    /// The next request can look the same and differ in its folder, which only
    /// the record of Codex tells.
    pub(super) fn forget_records(&mut self) {
        if self.codex() {
            self.lookup = Default::default();
        }
    }

    fn codex(&self) -> bool {
        matches!(self.harness.detector, Detector::Native(Harness::Codex))
    }

    /// The messages that the log of Codex does not have yet, and whether Codex
    /// lists each as waiting. None if the screen does not tell.
    fn waiting(&self, f: &Frame) -> Option<Vec<bool>> {
        let mut waiting = self
            .sent
            .iter()
            .filter(|s| s.index >= self.state.prompts)
            .peekable();
        // Every frame asks this, and there is mostly nothing to look for.
        if waiting.peek().is_none() {
            return Some(Vec::new());
        }
        let mut listed = codex_queue(f)?;
        let found = waiting
            .map(|sent| {
                // A long line is wrapped.
                let line = sent.text.trim().lines().next().unwrap_or_default();
                let at = listed.iter().position(|row| line.starts_with(row.as_str()));
                at.map(|at| listed.remove(at)).is_some()
            })
            .collect();
        Some(found)
    }

    /// Forget what Codex does not list. It can be withdrawn in Terminal, and
    /// another message then gets its number.
    fn forget_withdrawn(&mut self, f: &Frame) {
        let Some(waiting) = self.waiting(f) else {
            return;
        };
        let mut waiting = waiting.into_iter();
        let prompts = self.state.prompts;
        self.sent
            .retain(|s| s.index < prompts || waiting.next().unwrap());
        for (n, sent) in self
            .sent
            .iter_mut()
            .filter(|s| s.index >= prompts)
            .enumerate()
        {
            sent.index = prompts + n;
        }
    }

    /// The number that a message sent now will have in the log.
    pub(super) fn next_index(&mut self, f: &Frame) -> usize {
        if !self.codex() {
            return self.state.prompts;
        }
        self.forget_withdrawn(f);
        let last = self.sent.back().map_or(0, |sent| sent.index + 1);
        last.max(self.state.prompts)
    }

    /// The first turn of Codex can end before its observer joins, so nothing
    /// ever reports the message. The observer joins only after a turn began.
    pub(super) fn missed_first_turn(&self) -> bool {
        self.codex()
            && self.sending
            && self.pending.is_none()
            && self.state.prompts == 0
            && self.state.idle
            && self.state.session.is_some()
            && self.sent.back().is_some_and(|sent| sent.opens)
    }
}

impl Client {
    /// Codex lists a message that waits. That confirms it long before the log.
    pub(crate) fn sync_codex_queue(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = &mut self.chat else { return };
        if !chat.codex() || chat.pending.is_some() {
            return;
        }
        let Some(waiting) = chat.waiting(&self.frame) else {
            return;
        };
        let mut done = None;
        if chat.sending && waiting.last() == Some(&true) {
            chat.sending = false;
            done = chat.sent.back().map(|sent| sent.text.clone());
        }
        // The one on its way is no longer in the prompt and not yet anywhere.
        let lost = waiting.len() - usize::from(chat.sending && !waiting.is_empty());
        if waiting[..lost].contains(&false) {
            chat.leaving.get_or_insert_with(|| {
                cx.spawn(async move |this, cx| {
                    async_io::Timer::after(Duration::from_secs(1)).await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(chat) = &mut this.chat {
                            chat.leaving = None;
                            if !chat.sending {
                                chat.forget_withdrawn(&this.frame);
                                this.sync_codex_queue(cx);
                            }
                        }
                    });
                })
            });
        } else {
            chat.leaving = None;
        }
        let prompts = chat.state.prompts;
        let texts = chat.sent.iter().filter(|s| s.index >= prompts).zip(waiting);
        let items = texts
            .filter(|(_, listed)| *listed)
            .map(|(sent, _)| sent.text.clone())
            .collect();
        if self.conversation.set_queue(items, false) {
            cx.notify();
        }
        if let Some(text) = done {
            self.conversation.clear_sent_draft(&text, cx);
            self.status("Sent   ·   F6   Original terminal", cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::{CAPTURES, form::tests::frame, tests::Capture};

    /// The empty prompt of Codex below these rows.
    fn screen(rows: &str) -> Frame {
        let capture: Capture = serde_json::from_str(CAPTURES[1].1).unwrap();
        let mut screen: Frame = capture.empty.into();
        let above = frame(screen.cols, rows).lines;
        let (x, y) = screen.cursor.unwrap();
        screen.cursor = Some((x, y + above.len()));
        screen.lines.splice(0..0, above);
        assert!(Harness::Codex.accepts_prompt(&screen));
        screen
    }

    fn chat() -> Chat {
        let mut chat = Chat::new("codex", None).unwrap();
        chat.state.prompts = 1;
        chat
    }

    const LISTED: &str = "\
• Ran a command
  ↳ not a message

• Messages to be submitted after next tool call (press esc to interrupt)
  ↳ first line that is
    wrapped
  ↳ yes

• Queued follow-up inputs
  ↳ later
    ⇧ + ← edit last queued message
";

    #[test]
    fn codex_lists_what_waits_and_each_gets_its_own_number() {
        let listed = screen(LISTED);
        assert_eq!(codex_queue(&screen("• Working")), Some(Vec::new()));
        let mut chat = chat();
        for text in ["first line that is wrapped\nmore", "yes", "later", "yes"] {
            let index = chat.next_index(&listed);
            chat.remember(index, text.into());
        }
        let numbers: Vec<_> = chat.sent.iter().map(|sent| sent.index).collect();
        assert_eq!(numbers, [1, 2, 3, 4]);
        // The second "yes" is not there yet.
        assert_eq!(chat.waiting(&listed), Some(vec![true, true, true, false]));
        // A dialog in place of the prompt says nothing about them.
        let mut hidden = listed.clone();
        hidden.cursor = None;
        chat.forget_withdrawn(&hidden);
        assert_eq!(chat.sent.len(), 4);
        // The log has the first one now, and somebody withdrew the last.
        chat.state.prompts = 2;
        chat.forget_withdrawn(&listed);
        assert_eq!(chat.sent.len(), 3);
        assert_eq!(chat.next_index(&screen("• Working")), 2);
        assert_eq!(chat.sent.len(), 1);
    }

    #[test]
    fn a_new_request_never_shows_the_folder_of_the_last_one() {
        use crate::chat::form::Records;
        use crate::chat::form::codex::tests::{COMMAND, RUN, run};
        let screen = frame(48, RUN);
        let mut chat = chat();
        chat.state.permission = true;
        let folder = |chat: &Chat| Some(chat.dialog(&screen)?.request?.folder);
        chat.lookup.records = Some(Records::Codex(vec![run(COMMAND)]));
        let first = folder(&chat).unwrap();
        // The same command asks again, elsewhere. The screen cannot tell.
        chat.forget_records();
        assert_eq!(folder(&chat), None);
        let mut next = run(COMMAND);
        next.id = 8.into();
        next.params["cwd"] = serde_json::json!(format!("{first}2"));
        chat.lookup.records = Some(Records::Codex(vec![next]));
        assert_eq!(folder(&chat), Some(format!("{first}2")));
    }

    #[test]
    fn a_first_turn_that_nobody_saw_does_not_hold_the_next_message() {
        let mut chat = Chat::new("codex", None).unwrap();
        chat.state.idle = true;
        chat.remember(0, "Hi".into());
        chat.sent[0].opens = true;
        chat.sending = true;
        assert!(!chat.missed_first_turn());
        chat.state.session = Some(crate::worker::SessionKey::new("t"));
        assert!(chat.missed_first_turn());
        // The observer already followed the conversation.
        chat.sent[0].opens = false;
        assert!(!chat.missed_first_turn());
    }
}
