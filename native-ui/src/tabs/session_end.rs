//! The user signs out, restarts or shuts down. Unsaved work and running file
//! operations refuse. The user can still stay or end the session all the same,
//! so the questions here close nothing by themselves. Linux does not ask the
//! program. There GladTerm says in advance that it has unsaved work.
#[cfg(not(target_os = "linux"))]
use super::{
    Panel,
    unsaved::{Work, open},
};
use super::{Tabs, settings_window::SettingsWindow, unsaved::Going};
use crate::i18n::tr;
#[cfg(target_os = "linux")]
use crate::{
    chat_view::Draft,
    platform::session_end,
    views::{Views, host::HostView},
};
use gpui::{App, WindowHandle};
#[cfg(not(target_os = "linux"))]
use gpui::{Context, Window};
#[cfg(not(target_os = "linux"))]
use std::time::Instant;

fn main_windows(cx: &App) -> Vec<WindowHandle<Tabs>> {
    let windows = cx.windows();
    windows.iter().filter_map(|w| w.downcast()).collect()
}

/// Whether the end of the session would lose unsaved work, and whether it would
/// cut off a file operation.
fn at_stake(cx: &App) -> (bool, bool) {
    let mut unsaved = SettingsWindow::edited(cx).is_some();
    let mut busy = false;
    for main in main_windows(cx) {
        if let Ok(tabs) = main.read(cx) {
            unsaved = unsaved || tabs.replacing(cx) || tabs.has_work_at_stake(cx);
            busy |= (tabs.docks.panes.values()).any(|pane| pane.view.read(cx).busy());
        }
    }
    (unsaved, busy)
}

fn reason((unsaved, busy): (bool, bool)) -> Option<&'static str> {
    if unsaved {
        return Some(tr("Unsaved changes"));
    }
    busy.then(|| tr("Updating files…"))
}

#[cfg(target_os = "linux")]
impl Tabs {
    /// Linux looks while somebody types, so this copies no text. All windows go
    /// at once, and no other one keeps a document.
    fn has_work_at_stake(&self, cx: &App) -> bool {
        let editors = self.going_editors(&Going::Window);
        let mut panes = self.docks.panes.values();
        !self.kept_drafts.is_empty()
            || editors
                .iter()
                .any(|view| view.read(cx).editor_protected(cx))
            || panes.any(|pane| pane.view.read(cx).has_commit_message(cx))
            || !(self.unsaved_hosts(self.going_items(&Going::Window), cx)).is_empty()
            || self.pages.iter().any(|(_, client)| {
                let chat = &client.read(cx).conversation;
                chat.has_draft(cx) || chat.composing(cx)
            })
    }

    /// Ask the desktop to hold back a logout as long as something would be lost.
    /// Everything that can be unsaved, and whatever saves or drops it, notifies
    /// one of these views.
    pub(crate) fn hold_session(cx: &mut App) {
        let (changed, changes) = async_channel::bounded(1);
        watch::<Self>(&changed, cx);
        watch::<Draft>(&changed, cx);
        watch::<Views>(&changed, cx);
        watch::<HostView>(&changed, cx);
        watch::<SettingsWindow>(&changed, cx);
        watch::<super::search_window::SearchWindow>(&changed, cx);
        cx.on_window_closed(move |_, _| _ = changed.try_send(()))
            .detach();
        let hold = session_end::inhibitor(cx);
        cx.spawn(async move |cx| {
            let mut held = None;
            while changes.recv().await.is_ok() {
                // Look once while somebody types.
                async_io::Timer::after(std::time::Duration::from_secs(1)).await;
                let next = cx.update(|cx| reason(at_stake(cx)));
                // Also the same reason again, because the last try can have failed.
                if held.is_some() || next.is_some() {
                    held = next;
                    let _ = hold.try_send(next);
                }
            }
        })
        .detach();
    }
}

#[cfg(target_os = "linux")]
fn watch<T: 'static>(changed: &async_channel::Sender<()>, cx: &mut App) {
    let changed = changed.clone();
    cx.observe_new::<T>(move |_, _, cx| {
        let changed = changed.clone();
        cx.observe_self(move |_, _| _ = changed.try_send(()))
            .detach();
    })
    .detach();
}

#[cfg(not(target_os = "linux"))]
impl Tabs {
    /// What the end of the session would lose here, without what the user gave
    /// up when it was about to end before. All windows go at once, so another
    /// one does not keep a document.
    fn has_work_at_stake(&self, cx: &App) -> bool {
        let mut work = self.unsaved(&Going::Window, cx);
        for editor in self.going_editors(&Going::Window) {
            let stamps = editor.read(cx).unsaved_stamps(cx).into_iter();
            work.extend(stamps.map(Work::Document));
        }
        !open(work, &self.given_up.at(Instant::now())).is_empty()
    }

    /// Why the session cannot end now, if anything would be lost. The windows
    /// with unsaved work then ask about it.
    pub(crate) fn stops_session(cx: &mut App) -> Option<&'static str> {
        let stake = at_stake(cx);
        if stake.0 {
            // Answer the system first.
            cx.defer(Self::ask_about_work);
        }
        reason(stake)
    }

    fn ask_about_work(cx: &mut App) {
        if SettingsWindow::show_edits(cx) {
            return;
        }
        let mut asked = false;
        for main in main_windows(cx) {
            // A replacement that is being saved only shows.
            let _ = main.update(cx, |tabs, _, cx| tabs.search_saving(cx));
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
        let before = self.given_up.at(Instant::now());
        if open(self.unsaved(&Going::Window, cx), &before).is_empty() {
            return false;
        }
        w.activate_window();
        // Another question or a wait may be open.
        if self.panel.is_none() && self.dialog.is_none() {
            self.agreed.clone_from(&before);
            let settled = self.answered(&Going::Window, w, cx, move |tabs, w, cx| {
                let new = open(std::mem::take(&mut tabs.agreed), &before);
                tabs.given_up.add(new, Instant::now());
                tabs.show(w, cx);
                tabs.ask_and_stay(w, cx);
            });
            // The time of an answer starts at the click, not after the last question.
            if let Some(Panel::Unsaved(prompt)) = &mut self.panel {
                prompt.ask_only_this();
            }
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
