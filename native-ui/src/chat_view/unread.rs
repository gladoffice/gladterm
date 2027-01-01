//! Input that was on its way when a program asked something must not answer it.
//! This holds for a form, a permission card and the original prompt. Clicks
//! count at once.
use crate::Client;
use gpui::{App, ClickEvent, Context, Window};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

/// Nobody can have read a new question sooner.
const UNREAD: Duration = Duration::from_millis(500);

/// What waits for an answer and where Chat shows it.
#[derive(Clone, Copy, PartialEq)]
enum Question {
    /// Also shown as the original prompt.
    Form {
        page: usize,
        original: bool,
    },
    Card(u64),
    /// A dialog that only the original prompt shows.
    Dialog,
}

/// The last question that was on the screen, and since when.
#[derive(Default)]
pub(crate) struct Seen(Rc<Cell<Option<(Question, Instant)>>>);

/// Whether a click on an unread question must not decide it. Keys reach a button
/// of a card also through the list of all buttons, which `answering` cannot tell.
pub(super) fn too_soon(click: &ClickEvent, unread: bool) -> bool {
    unread && matches!(click, ClickEvent::Keyboard(_))
}

impl Client {
    fn question(&self) -> Option<Question> {
        let chat = self.chat.as_ref().filter(|_| self.in_chat())?;
        if let Some(request) = self.permission_request() {
            return Some(Question::Card(request.key));
        }
        // One that is hidden now can wait behind a dialog without a form.
        if let Some(form) = chat.form.as_ref().filter(|form| form.shown().is_some()) {
            return Some(Question::Form {
                page: form.opened(),
                original: !self.form_visible(),
            });
        }
        chat.dialog_open(&self.frame).then_some(Question::Dialog)
    }

    /// Whether a question was not on the screen for long enough.
    pub(crate) fn unread(&self) -> bool {
        self.question().is_some_and(|now| {
            let seen = self.question_seen.0.get();
            seen.is_none_or(|(question, at)| question != now || at.elapsed() < UNREAD)
        })
    }

    /// Whether keys go to what asks, and not to a draft or the messages.
    fn answering(&self, w: &Window, cx: &App) -> bool {
        let form = self.chat.as_ref().and_then(|chat| chat.form.as_ref());
        form.is_some_and(|form| form.has_keys(w, cx))
            || self.permission_focused(w)
            || self.original_active() && self.focus.is_focused(w)
    }

    /// Every key of this pane comes here first. One that is dropped counts again
    /// after its release.
    pub(crate) fn drops_key(&mut self, w: &Window, cx: &App) -> bool {
        let drops = self.unread() && self.answering(w, cx);
        self.swallow_held |= drops;
        drops
    }

    /// Note what this frame shows. Keys that waited behind a busy window come
    /// before the next one.
    pub(crate) fn watch_question(&mut self, w: &Window, cx: &Context<Self>) {
        let Some(now) = self.question() else {
            return self.forget_question();
        };
        let seen = self.question_seen.0.clone();
        if seen.get().is_some_and(|(question, _)| question == now) {
            return;
        }
        // The first repeat of a held key can come after the pause.
        self.swallow_held |= self.answering(w, cx);
        w.on_next_frame(move |_, _| seen.set(Some((now, Instant::now()))));
    }

    /// The next dialog can look the same. Terminal only hides this one.
    pub(super) fn forget_question(&self) {
        if self.in_chat() && self.question().is_none() {
            self.question_seen.0.set(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_mouse_decides_an_unread_request() {
        let key = ClickEvent::Keyboard(Default::default());
        let mouse = ClickEvent::Mouse(Default::default());
        assert!(too_soon(&key, true) && !too_soon(&key, false));
        assert!(!too_soon(&mouse, true) && !too_soon(&mouse, false));
    }
}
