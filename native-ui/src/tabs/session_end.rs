//! The user signs out, restarts or shuts down. Unsaved work and running file
//! operations refuse. The user can still stay or end the session all the same,
//! so the questions here close nothing by themselves.
use super::{
    Panel, Tabs,
    settings_window::SettingsWindow,
    unsaved::{Going, Work, open},
};
use crate::i18n::tr;
use gpui::{App, Context, Window, WindowHandle};
use std::time::Duration;

/// An answer to discard is for the sign-out that asked. The user has this long to
/// start it again, which covers the minute that macOS counts down. Whoever works
/// on is asked again next time.
const ANSWER: Duration = Duration::from_secs(120);

fn main_windows(cx: &App) -> Vec<WindowHandle<Tabs>> {
    let windows = cx.windows();
    windows.iter().filter_map(|w| w.downcast()).collect()
}

impl Tabs {
    /// Why the session cannot end now, if anything would be lost. The windows
    /// with unsaved work then ask about it.
    pub(crate) fn stops_session(cx: &mut App) -> Option<&'static str> {
        let mut unsaved = SettingsWindow::edited(cx).is_some();
        let mut busy = false;
        for main in main_windows(cx) {
            let _ = main.update(cx, |tabs, _, cx| {
                unsaved |= tabs.search_saving(cx) || !tabs.work_at_stake(cx).is_empty();
                busy |= (tabs.docks.panes.values()).any(|pane| pane.view.read(cx).busy());
            });
        }
        if unsaved {
            // Answer the system first.
            cx.defer(Self::ask_about_work);
            return Some(tr("Unsaved changes"));
        }
        busy.then(|| tr("Updating files…"))
    }

    fn ask_about_work(cx: &mut App) {
        if SettingsWindow::show_edits(cx) {
            return;
        }
        let mut asked = false;
        for main in main_windows(cx) {
            asked |= main.update(cx, Self::ask_and_stay).unwrap_or(false);
        }
        if asked {
            return;
        }
        // Two windows share the document, so neither alone would lose it.
        for main in main_windows(cx) {
            if main
                .update(cx, Self::show_unsaved_document)
                .unwrap_or(false)
            {
                return;
            }
        }
    }

    /// Bring this window to the front if it alone has unsaved work, and ask about
    /// files and commit messages. A draft in a pane only shows. One of a detached
    /// session has no pane, so the user can keep the window or close it.
    fn ask_and_stay(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if open(self.unsaved(&Going::Window, cx), &self.given_up).is_empty() {
            return false;
        }
        w.activate_window();
        // Another question or a wait may be open.
        if self.panel.is_none() && self.dialog.is_none() {
            self.agreed.clone_from(&self.given_up);
            let settled = self.answered(&Going::Window, w, cx, |tabs, w, cx| {
                tabs.given_up = std::mem::take(&mut tabs.agreed);
                tabs.given_up_ends = Some(cx.spawn(async move |this, cx| {
                    async_io::Timer::after(ANSWER).await;
                    let _ = this.update(cx, |tabs, _| tabs.given_up.clear());
                }));
                tabs.show(w, cx);
                tabs.ask_and_stay(w, cx);
            });
            let drafts = self.unanswered_drafts(&Going::Window, cx);
            if settled && drafts.iter().any(|work| matches!(work, Work::Kept(..))) {
                self.quitting = false;
                self.present(Panel::DiscardWindow(drafts), w, cx);
            }
        }
        true
    }

    fn show_unsaved_document(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut editors = self.going_editors(&Going::Window).into_iter();
        let Some(editor) = editors.find(|view| view.read(cx).editor_protected(cx)) else {
            return false;
        };
        w.activate_window();
        if self.panel.is_none() && self.dialog.is_none() {
            let dirty = editor.read(cx).dirty_documents(cx).next();
            if let Some(document) = dirty.map(|(_, focus)| focus.clone()) {
                editor.update(cx, |view, cx| view.select_buffer(&document, cx));
            }
            if let Some(item) = self.editor_item(&editor) {
                self.open_tool(item, w, cx);
            }
        }
        true
    }

    /// What the end of the session would lose here, without what the user gave
    /// up when it was about to end before. All windows go at once, so another
    /// one does not keep a document.
    fn work_at_stake(&self, cx: &App) -> Vec<Work> {
        let mut work = self.unsaved(&Going::Window, cx);
        for editor in self.going_editors(&Going::Window) {
            let stamps = editor.read(cx).unsaved_stamps(cx).into_iter();
            work.extend(stamps.map(Work::Document));
        }
        open(work, &self.given_up)
    }

    /// Keep the layout and the conversations of all windows. The session ends
    /// right after this, so running file operations are canceled.
    pub(crate) fn save_at_session_end(cx: &mut App) {
        Self::learn_at_logout(cx);
        // All windows together.
        let until = std::time::Instant::now() + super::workspace::LOGOUT;
        for main in main_windows(cx) {
            let _ = main.update(cx, |tabs, w, cx| tabs.save_at_logout(until, w, cx));
        }
    }
}
