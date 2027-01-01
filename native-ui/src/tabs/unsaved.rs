//! Nothing unsaved goes without the user's answer. An answer covers only the work
//! that the user saw. Every way to close asks through `answered`, first and again
//! right before the panes or the window go. What was typed since then, or lost
//! its other owner, gets a question of its own.
use super::{Panel, Tabs, docks::Item, settings_window::SettingsWindow};
use crate::{
    i18n::tr,
    views::{self, Stamp, Views},
};
use gpui::{App, Context, Entity, EntityId, Window};
use std::collections::HashSet;
#[cfg(any(target_os = "macos", windows, test))]
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Work {
    /// An edited document that no other Editor keeps.
    Document(Stamp),
    /// A commit message in a Git view.
    Message(EntityId, String),
    /// The message in the Chat of a pane.
    Draft(EntityId, String),
    /// The draft of a detached session, which this window alone has.
    Kept(u64, String),
    /// Edits in Settings, which closes with the last window. Only the user can
    /// save or discard them there.
    Settings(String),
    /// An edited file of a host.
    HostText(views::host::Stamp),
}

/// What closes.
#[derive(Clone)]
pub(super) enum Going {
    Window,
    Panes(HashSet<u64>),
    /// A view in a dock.
    View(Item),
}

/// What nobody has answered for.
pub(super) fn open(work: Vec<Work>, agreed: &[Work]) -> Vec<Work> {
    work.into_iter().filter(|w| !agreed.contains(w)).collect()
}

/// What the user gave up when the session was about to end, and when. An answer is
/// for the sign-out that asked. The user has [`Self::LASTS`] to start it again,
/// which covers the minute that macOS counts down. Another answer does not extend
/// it. Whoever works on is asked again next time.
#[cfg(any(target_os = "macos", windows, test))]
#[derive(Default)]
pub(super) struct GivenUp(Vec<(Work, Instant)>);

#[cfg(any(target_os = "macos", windows, test))]
impl GivenUp {
    const LASTS: Duration = Duration::from_secs(120);

    pub(super) fn at(&self, now: Instant) -> Vec<Work> {
        let valid = self
            .0
            .iter()
            .filter(|(_, since)| now - *since < Self::LASTS);
        valid.map(|(work, _)| work.clone()).collect()
    }

    pub(super) fn add(&mut self, work: Vec<Work>, now: Instant) {
        self.0.retain(|(_, since)| now - *since < Self::LASTS);
        self.0.extend(work.into_iter().map(|work| (work, now)));
    }
}

fn drafts(work: Vec<Work>) -> Vec<Work> {
    work.into_iter()
        .filter(|w| matches!(w, Work::Draft(..) | Work::Kept(..)))
        .collect()
}

impl Tabs {
    pub(super) fn going_items(&self, going: &Going) -> Vec<&Item> {
        match going {
            Going::Window => self.items().collect(),
            Going::Panes(keys) => keys.iter().filter_map(|k| self.tools.get(k)).collect(),
            Going::View(item) => self.items().filter(|other| *other == item).collect(),
        }
    }

    pub(super) fn going_editors(&self, going: &Going) -> Vec<Entity<Views>> {
        let items = self.going_items(going).into_iter();
        items.filter_map(|item| self.editor(item)).collect()
    }

    /// What would be lost now.
    pub(super) fn unsaved(&self, going: &Going, cx: &App) -> Vec<Work> {
        let editors = self.going_editors(going);
        let mut work = Vec::new();
        for editor in &editors {
            let view = editor.read(cx);
            let documents = view.documents_to_confirm(&editors, cx).into_iter();
            work.extend(documents.filter_map(|d| Some(Work::Document(view.stamp(&d, cx)?))));
        }
        for item in self.going_items(going) {
            if let Some(pane) = self.docks.panes.get(item)
                && let Some(text) = pane.view.read(cx).commit_message(cx)
            {
                work.push(Work::Message(pane.view.entity_id(), text));
            }
        }
        for view in self.unsaved_hosts(self.going_items(going), cx) {
            work.extend(view.read(cx).stamp(cx).map(Work::HostText));
        }
        for (key, client) in &self.pages {
            let goes = match going {
                Going::Window => true,
                Going::Panes(keys) => keys.contains(key),
                Going::View(_) => false,
            };
            let chat = &client.read(cx).conversation;
            if goes && (chat.has_draft(cx) || chat.composing(cx)) {
                let text = chat.editor.read(cx).text().to_owned();
                work.push(Work::Draft(client.entity_id(), text));
            }
        }
        if matches!(going, Going::Window) {
            let kept = self.kept_drafts.iter();
            work.extend(kept.map(|(id, draft)| Work::Kept(*id, draft.text().to_owned())));
            let windows = cx.windows();
            let last = (windows.iter().filter_map(|w| w.downcast::<Self>())).count() < 2;
            let edits = last.then(|| SettingsWindow::edits(cx)).flatten();
            work.extend(edits.map(Work::Settings));
        }
        work
    }

    /// What came after `agreed`, for commands, which refuse instead of asking.
    pub(super) fn unsaved_since(&self, agreed: &[Work], going: &Going, cx: &App) -> bool {
        !open(self.unsaved(going, cx), agreed).is_empty()
    }

    fn unanswered(&self, going: &Going, cx: &App) -> Vec<Work> {
        open(self.unsaved(going, cx), &self.agreed)
    }

    pub(super) fn unanswered_drafts(&self, going: &Going, cx: &App) -> Vec<Work> {
        drafts(self.unanswered(going, cx))
    }

    /// The user keeps or discards the drafts as they are now.
    pub(super) fn agree_to_drafts(&mut self, keys: &HashSet<u64>, cx: &App) {
        let work = self.unanswered_drafts(&Going::Panes(keys.clone()), cx);
        self.agreed.extend(work);
    }

    /// Whether files and commit messages are settled. If not, this asks and runs
    /// `next` after the answer, which has to check again.
    pub(super) fn answered(
        &mut self,
        going: &Going,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> bool {
        let work = self.unanswered(going, cx);
        if work.iter().any(|w| matches!(w, Work::Settings(_))) {
            self.show(w, cx);
            self.show_message(tr("Save or discard your edits first.").into(), cx);
            SettingsWindow::show_edits(cx);
            return false;
        }
        if (work.iter()).any(|w| matches!(w, Work::Document(_) | Work::HostText(_))) {
            self.ask_save_views(going, w, cx, next);
            return false;
        }
        let messages: Vec<_> = work
            .into_iter()
            .filter(|w| matches!(w, Work::Message(..)))
            .collect();
        if !messages.is_empty() {
            self.ask_discard_messages(messages, w, cx, next);
            return false;
        }
        true
    }

    /// The last check before the window goes. The layout can be saved again.
    pub(super) fn window_answered(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.answered_window(w, cx, |tabs, w, cx| {
            if tabs.save_before_close(w, cx) {
                w.remove_window();
            }
        })
    }

    /// The same with drafts, which have a question of their own.
    pub(super) fn answered_window(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> bool {
        if !self.answered(&Going::Window, w, cx, next) {
            return false;
        }
        let drafts = self.unanswered_drafts(&Going::Window, cx);
        if drafts.is_empty() {
            return true;
        }
        // A question about the drafts of some tabs comes first.
        if !matches!(self.panel, Some(Panel::Detach(_))) {
            self.present(Panel::DiscardWindow(drafts), w, cx);
        }
        false
    }

    /// Panes of ended sessions that got new text meanwhile.
    pub(super) fn panes_with_new_work(
        &self,
        keys: &HashSet<u64>,
        agreed: &[Work],
        cx: &App,
    ) -> HashSet<u64> {
        let fresh = |key: &u64| {
            let pane = HashSet::from([*key]);
            self.unsaved_since(agreed, &Going::Panes(pane), cx)
        };
        keys.iter().copied().filter(fresh).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_covers_only_what_the_user_saw() {
        let pane = |id: u64| EntityId::from(id);
        let draft = |id, text: &str| Work::Draft(pane(id), text.into());
        let stamp = |id, revision| Work::Document(Stamp::test(pane(id), revision));
        let agreed = [draft(1, "seen"), stamp(2, 4)];
        assert!(open(agreed.to_vec(), &agreed).is_empty());
        // Nothing is wrong if some of it is gone by now.
        assert!(open(vec![stamp(2, 4)], &agreed).is_empty());
        // Another document, more text or another edit needs a new answer.
        for new in [stamp(3, 4), draft(1, "seen, and more"), stamp(2, 5)] {
            let work = vec![agreed[0].clone(), new.clone()];
            assert_eq!(open(work, &agreed), [new]);
        }
    }

    #[test]
    fn another_answer_does_not_extend_an_older_one() {
        let work = |text: &str| Work::Draft(EntityId::from(1), text.into());
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut given_up = GivenUp::default();
        given_up.add(vec![work("a")], start);
        given_up.add(vec![work("b")], after(100));
        assert_eq!(given_up.at(after(119)), [work("a"), work("b")]);
        assert_eq!(given_up.at(after(120)), [work("b")]);
        given_up.add(vec![], after(130));
        assert_eq!(given_up.at(after(130)), [work("b")]);
        assert!(given_up.at(after(220)).is_empty());
    }

    #[test]
    fn a_discarded_edit_says_nothing_about_another_page() {
        // Saving allows another page, which counts its edits from the start.
        let seen = Stamp::test(EntityId::from(1), 1);
        let discarded = [Work::Document(seen.clone())];
        assert!(open(discarded.to_vec(), &discarded).is_empty());
        let edit = Work::Document(seen.on_another_page());
        assert_eq!(open(vec![edit.clone()], &discarded), [edit]);
    }

    #[test]
    fn only_drafts_count_in_the_question_about_drafts() {
        let id = EntityId::from(1);
        let draft = Work::Draft(id, "a".into());
        let kept = Work::Kept(7, "b".into());
        let message = Work::Message(id, "c".into());
        assert_eq!(
            drafts(vec![message, draft.clone(), kept.clone()]),
            [draft, kept]
        );
    }
}
