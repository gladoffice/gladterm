//! Claude emits a submission as soon as it queues a busy follow-up. Editing
//! the queue in Terminal doesn't undo that hook or change its ordinal.
use super::{Chat, Conversation};
use crate::platform::transcript::{QueueBookmark, QueueResult};

pub(super) struct Sent {
    pub index: usize,
    pub text: String,
    pub links: Vec<gladterm_plugin::Link>,
    pub bookmark: Option<QueueBookmark>,
    pub withdrawn: bool,
    /// How many notices there were when it was sent.
    pub notices: usize,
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
