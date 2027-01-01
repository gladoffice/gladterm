//! Claude emits a submission as soon as it queues a busy follow-up. Editing
//! the queue in Terminal doesn't undo that hook or change its ordinal.
use super::{Chat, Client, Context, Conversation, Detector, Duration, Harness};
use crate::{
    i18n::msg,
    platform::transcript::{QueueBookmark, QueueResult},
    wire::Frame,
    worker::rich,
};
use gladterm_plugin::Block;

pub(super) struct Sent {
    pub index: usize,
    pub text: String,
    /// Its lines in Chat, formatted once.
    pub shown: Vec<(Block, rich::Line)>,
    pub bookmark: Option<QueueBookmark>,
    pub withdrawn: bool,
    /// The last list of Codex that could be read shows it.
    pub listed: bool,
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
                    if sent.withdrawn {
                        sent.shown = rich::prompt(&msg("Not sent   ·   {}", &[&sent.text]));
                    }
                }
            }
        }
    }
}

/// The messages that Codex lists above its prompt, in the order in which it
/// will take them.
#[derive(Debug, Default, PartialEq)]
struct Listed {
    /// The first row of each, and whether more rows follow.
    rows: Vec<(String, bool)>,
    /// So many join the running turn. A new message comes right after them.
    steers: usize,
}

/// None if a dialog or another view hides the list. Then nobody can tell.
fn codex_queue(f: &Frame) -> Option<Listed> {
    Some(codex_list(f, super::codex_input_row(f)?))
}

/// What Codex lists above this row, where its input starts.
fn codex_list(f: &Frame, end: usize) -> Listed {
    let mut found = Listed::default();
    let mut group = Vec::new();
    let mut more = false;
    for row in super::rows(f).take(end).collect::<Vec<_>>().iter().rev() {
        if let Some(text) = row.strip_prefix("↳ ") {
            group.push((text.to_owned(), std::mem::take(&mut more)));
        } else if row.starts_with("• ") {
            if row.starts_with("• Messages to be submitted")
                || row.starts_with("• Queued follow-up")
            {
                if row.starts_with("• Messages to be submitted after") {
                    found.steers = group.len();
                }
                found.rows.append(&mut group);
            }
            group.clear();
            more = false;
        } else {
            more = !row.is_empty();
        }
    }
    found.rows.reverse();
    found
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

    /// The messages that the log does not have yet.
    fn unlogged(&self) -> impl DoubleEndedIterator<Item = &Sent> {
        self.sent
            .iter()
            .filter(|sent| sent.index >= self.state.prompts)
    }

    /// The number that the list of Codex gives to each message that the log does
    /// not have yet. The user can add, edit and withdraw others in Terminal.
    /// None if the screen does not tell.
    fn waiting(&self, f: &Frame) -> Option<Vec<Option<usize>>> {
        // Every frame asks this, and there is mostly nothing to look for.
        if self.unlogged().next().is_none() {
            return Some(Vec::new());
        }
        Some(self.places(codex_queue(f)?))
    }

    fn places(&self, listed: Listed) -> Vec<Option<usize>> {
        let prompts = self.state.prompts;
        let mut rows = listed.rows;
        // Terminal can list the same text before the one that is on its way.
        let mut on_its_way = self.sending && self.pending.is_none();
        // Of two that look the same, the last one is newer.
        let mut found: Vec<_> = self
            .unlogged()
            .rev()
            .map(|sent| {
                let new = std::mem::take(&mut on_its_way);
                let line = sent
                    .text
                    .trim()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim_end();
                let at = rows.iter().rposition(|(row, more)| {
                    !row.is_empty() && (line == row || *more && line.starts_with(row.as_str()))
                })?;
                if new && prompts + at < sent.index {
                    return None;
                }
                rows[at].0.clear();
                Some(prompts + at)
            })
            .collect();
        found.reverse();
        found
    }

    /// Follow the list of Codex, once the log had time to tell the same.
    fn settle(&mut self, f: &Frame) {
        let Some(waiting) = self.waiting(f) else {
            return;
        };
        let mut waiting = waiting.into_iter();
        let prompts = self.state.prompts;
        self.sent.retain_mut(|sent| {
            if sent.index < prompts {
                return true;
            }
            let number = waiting.next().unwrap();
            sent.index = number.unwrap_or(sent.index);
            number.is_some()
        });
    }

    /// Remember which messages the list shows.
    fn note_listed(&mut self, waiting: &[Option<usize>]) {
        let logged = self.state.prompts;
        let unlogged = self.sent.iter_mut().filter(|sent| sent.index >= logged);
        for (sent, place) in unlogged.zip(waiting) {
            sent.listed = place.is_some();
        }
    }

    /// Nobody reads the log behind Terminal. A message that goes from the list
    /// back into the prompt there must not give its text to what is sent instead.
    /// An interrupted turn gives back all of them in one prompt. Without a list
    /// to read, nobody can tell, so all stay.
    fn forget_edited(&mut self, f: &Frame) {
        if !self.codex() || self.unlogged().next().is_none() {
            return;
        }
        let Some(row) = super::codex_input_start(f) else {
            return;
        };
        let prompt = super::rows(f).nth(row).unwrap_or_default();
        let shown = prompt.trim_start_matches('›').trim();
        let mut places = self.places(codex_list(f, row)).into_iter();
        let logged = self.state.prompts;
        let mut back = false;
        self.sent.retain_mut(|sent| {
            if sent.index < logged {
                return true;
            }
            let listed = places.next().is_some_and(|place| place.is_some());
            if listed || !std::mem::take(&mut sent.listed) {
                sent.listed = listed;
                return true;
            }
            // Codex shortens a long message. Another paste has another length.
            let count = sent.text.chars().count();
            back |= super::shows(shown, &sent.text)
                || shown.starts_with(&format!("[Pasted Content {count} chars]"));
            !back
        });
    }

    /// The number that a message sent now will have in the log.
    pub(super) fn next_index(&self, f: &Frame) -> usize {
        let prompts = self.state.prompts;
        if !self.codex() {
            return prompts;
        }
        let steers = codex_queue(f).map_or(0, |listed| listed.steers);
        let last = self.sent.iter().map(|sent| sent.index + 1).max();
        last.unwrap_or(0).max(prompts + steers)
    }

    /// The list and the log of Codex differ, so a new message has no sure number.
    pub(super) fn unsettled(&self) -> bool {
        self.leaving.is_some()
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
        let reads = self.in_chat();
        let Some(chat) = &mut self.chat else { return };
        if !reads {
            return chat.forget_edited(&self.frame);
        }
        if !chat.codex() || chat.pending.is_some() {
            return;
        }
        let Some(waiting) = chat.waiting(&self.frame) else {
            return;
        };
        chat.note_listed(&waiting);
        let mut done = None;
        if chat.sending && matches!(waiting.last(), Some(Some(_))) {
            chat.sending = false;
            done = chat.sent.back().map(|sent| sent.text.clone());
        }
        // The one on its way is no longer in the prompt and not yet anywhere.
        let sure = waiting.len() - usize::from(chat.sending && !waiting.is_empty());
        if !chat
            .unlogged()
            .zip(&waiting[..sure])
            .all(|(sent, new)| Some(sent.index) == *new)
        {
            chat.leaving.get_or_insert_with(|| {
                cx.spawn(async move |this, cx| {
                    async_io::Timer::after(Duration::from_secs(1)).await;
                    let _ = this.update(cx, |this, cx| {
                        let reads = this.in_chat();
                        if let Some(chat) = &mut this.chat {
                            chat.leaving = None;
                            // A message that waits for this has no number yet.
                            if reads && (!chat.sending || chat.pending.is_some()) {
                                chat.settle(&this.frame);
                                this.sync_codex_queue(cx);
                            }
                        }
                    });
                })
            });
        } else {
            chat.leaving = None;
        }
        let items = chat
            .unlogged()
            .zip(waiting)
            .filter(|(_, listed)| listed.is_some())
            .map(|(sent, _)| sent.text.clone())
            .collect();
        if self.conversation.set_queue(items, false) {
            cx.notify();
        }
        if let Some(text) = done {
            self.message_sent(&text, cx);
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
        assert_eq!(codex_queue(&screen("• Working")), Some(Listed::default()));
        let mut chat = chat();
        for text in ["first line that is wrapped\nmore", "yes", "later", "no"] {
            let index = chat.next_index(&listed);
            chat.remember(index, text.into());
        }
        // Each comes after those that Terminal already lists for this turn.
        let numbers = |chat: &Chat| chat.sent.iter().map(|sent| sent.index).collect::<Vec<_>>();
        assert_eq!(numbers(&chat), [3, 4, 5, 6]);
        // The last one is not there yet.
        let places = vec![Some(1), Some(2), Some(3), None];
        assert_eq!(chat.waiting(&listed), Some(places));
        // A dialog in place of the prompt says nothing about them.
        let mut hidden = listed.clone();
        hidden.cursor = None;
        chat.settle(&hidden);
        assert_eq!(chat.sent.len(), 4);
        chat.settle(&listed);
        assert_eq!(numbers(&chat), [1, 2, 3]);
        assert_eq!(chat.next_index(&listed), 4);
        chat.settle(&screen("• Working"));
        assert!(chat.sent.is_empty());
        assert_eq!(chat.next_index(&screen("• Working")), 1);
    }

    #[test]
    fn a_message_of_terminal_never_stands_for_that_of_chat() {
        let head = "• Messages to be submitted after next tool call\n";
        let mut chat = chat();
        let index = chat.next_index(&screen(&format!("{head}  ↳ yes\n")));
        assert_eq!(index, 2);
        chat.remember(index, "yes, but later".into());
        assert_eq!(
            chat.waiting(&screen(&format!("{head}  ↳ yes\n"))),
            Some(vec![None])
        );
        let both = screen(&format!("{head}  ↳ yes\n  ↳ yes, but later\n"));
        assert_eq!(chat.waiting(&both), Some(vec![Some(2)]));
        // The same first line is no proof either while the new one is on its way.
        chat.sent[0].text = "yes\nbut later".into();
        chat.sending = true;
        let old = screen(&format!("{head}  ↳ yes\n"));
        assert_eq!(chat.waiting(&old), Some(vec![None]));
        let new = screen(&format!("{head}  ↳ yes\n  ↳ yes\n    but later\n"));
        assert_eq!(chat.waiting(&new), Some(vec![Some(2)]));
        chat.sent[0].text = "yes, but later".into();
        chat.sending = false;
        // The log has the one of Terminal.
        chat.state.prompts = 2;
        assert!(!chat.state.took("yes, but later", index, 0));
        let one = screen(&format!("{head}  ↳ yes, but later\n"));
        assert_eq!(chat.waiting(&one), Some(vec![Some(2)]));
    }

    #[test]
    fn a_message_that_codex_gave_back_keeps_no_number_in_terminal() {
        let mut chat = chat();
        chat.remember(0, "logged".into());
        chat.remember(1, "given back".into());
        chat.state.status = "Interrupted";
        assert!(!chat.leave_pty_chat());
        assert_eq!(chat.sent.len(), 1);
        assert_eq!(chat.sent[0].text, "logged");
    }

    #[test]
    fn a_message_edited_in_terminal_gives_its_text_to_no_other() {
        let prompt = |mut screen: Frame, text: &'static str| {
            let (_, y) = screen.cursor.unwrap();
            let mut row = screen.lines[y].to_vec();
            row[2].1 = text.into();
            screen.lines[y] = row.into();
            screen
        };
        let one = "• Queued follow-up inputs\n  ↳ the first message\n";
        let two = format!("{one}  ↳ the second message\n");
        let working = || screen("• Working");
        // Which messages of Chat are left after these screens.
        let left = |screens: &[Frame]| {
            let mut chat = chat();
            chat.remember(0, "logged".into());
            chat.remember(1, "the first message".into());
            chat.remember(2, "the second message\nand more".into());
            for screen in screens {
                chat.forget_edited(screen);
            }
            chat.sent.iter().map(|s| s.index).collect::<Vec<_>>()
        };
        let edit = prompt(screen(one), "the second message");
        assert_eq!(left(&[screen(&two), edit]), [0, 1]);
        // One with the same words still waits, or the user writes another.
        for text in ["the first message", "another message"] {
            assert_eq!(left(&[screen(&two), prompt(screen(&two), text)]), [0, 1, 2]);
        }
        // Codex took both. Up only recalls a message that it already has.
        let recalled = prompt(working(), "the first message");
        assert_eq!(left(std::slice::from_ref(&recalled)), [0, 1, 2]);
        assert_eq!(
            left(&[screen(&two), working(), recalled.clone()]),
            [0, 1, 2]
        );
        // A long text that the user pastes there is no message of Chat.
        let pasted = prompt(working(), "[Pasted Content 5000 chars]");
        assert_eq!(left(&[screen(&two), pasted.clone()]), [0, 1, 2]);
        let mut lower = pasted;
        lower.cursor = lower.cursor.map(|(x, y)| (x, y + 1));
        assert_eq!(left(&[screen(&two), lower]), [0, 1, 2]);
        // This has the length of the second message.
        let long = prompt(screen(one), "[Pasted Content 27 chars]");
        assert_eq!(left(&[screen(&two), long]), [0, 1]);
        // An interrupted turn gives back both. The cursor is in a later row.
        assert_eq!(left(&[screen(&two), recalled.clone()]), [0]);
        let mut lower = recalled;
        lower.cursor = lower.cursor.map(|(x, y)| (x, y + 1));
        assert_eq!(left(&[screen(&two), lower]), [0]);
        // The user writes several rows that begin like one that still waits.
        let mut draft = prompt(screen(&two), "the first message");
        draft.cursor = draft.cursor.map(|(x, y)| (x, y + 1));
        assert_eq!(left(&[screen(&two), draft]), [0, 1, 2]);
        // A view that hides the list does not say that it is empty.
        let mut hidden = prompt(working(), "the first message");
        hidden.modes.clear();
        assert_eq!(left(&[screen(&two), hidden]), [0, 1, 2]);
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
