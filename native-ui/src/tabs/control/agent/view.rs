//! `agent view` and `agent draft`. Both work on the pane of an agent and never
//! write to its program.
use super::{Answer, Order};
use crate::{
    Client, Handoff, Mode, Projection,
    chat::deliver::{WATCHING, WRITING},
    platform::input::Switch,
    tabs::Tabs,
    views::control::{failed, settle},
};
use anyhow::{Result, ensure};
use gladterm_control::commands::{
    Failure,
    agent::{Drafted, Shown, View},
};
use gpui::{App, Context, Entity, Window};

fn no_chat() -> Failure {
    Failure::missing("No agent with Chat runs in this terminal. See agent list.")
}

/// Why nothing opens Chat now.
pub(in crate::tabs) fn disabled() -> Failure {
    Failure::denied(
        "Chat mode is disabled in Settings. Run gladterm settings set chat_disabled=false to allow it.",
    )
}

impl Client {
    /// As the switch in the title bar. Chat sleeps while its tab is hidden.
    fn shown(&self) -> View {
        if matches!(self.mode, Mode::Chat(_) | Mode::Sleeping) {
            View::Chat
        } else {
            View::Terminal
        }
    }

    /// The user composes text, answers a review or has asked for a switch.
    pub(crate) fn busy(&self, cx: &App) -> bool {
        self.composing(cx)
            || self.handoff.is_some()
            || matches!(self.mode, Mode::Sending { .. } | Mode::Review { .. })
    }

    /// Whether `view` needs a switch, or why F6 would not make it now.
    fn needs_switch(&self, view: View, cx: &App) -> Result<bool, Failure> {
        match self.handoff {
            Some(Handoff::Chat) if view == View::Chat => return Ok(false),
            Some(Handoff::Terminal) if view == View::Terminal => return Ok(false),
            None if view == self.shown() => return Ok(false),
            _ => {}
        }
        if self.feed.is_none() {
            return Err(no_chat());
        }
        if view == View::Chat && self.chat_off(cx) {
            return Err(disabled());
        }
        Err(Failure::denied(
            if matches!(self.mode, Mode::Disconnected) {
                "The pane lost its connection. Reconnect it in the window first."
            } else if self.busy(cx) || self.menu.is_some() {
                "The user is typing or has something open in this pane. Try again later."
            } else {
                return Ok(true);
            },
        ))
    }

    fn show_as(&mut self, view: View, gate: Switch, w: &mut Window, cx: &mut Context<Self>) {
        match view {
            // It opens with its tab.
            View::Chat if self.area.is_none() => self.switch(Mode::Sleeping, w, cx),
            View::Chat => self.begin_handoff(Handoff::Chat, gate, w, cx),
            View::Terminal => self.begin_handoff(Handoff::Terminal, gate, w, cx),
        }
    }

    /// Fill the composer. Returns whether another draft was there. `pressed` is
    /// a press of the user on a button that offers this text, who sees all of it in
    /// the box or has just allowed it.
    pub(crate) fn put_draft(
        &mut self,
        text: &str,
        replace: bool,
        pressed: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool> {
        let chat = self.chat.as_ref().ok_or_else(no_chat)?;
        ensure!(!self.chat_off(cx), disabled());
        ensure!(
            self.shown() == View::Chat,
            failed("This terminal shows no Chat. Use agent view chat first.")
        );
        ensure!(!self.view.watching(), Failure::denied(WATCHING));
        ensure!(
            !self.busy(cx) && !self.submitting() && !self.original_active(),
            Failure::denied(WRITING)
        );
        let text = if pressed {
            chat.harness.offered(text)
        } else {
            chat.harness.message(text)
        };
        let text = text.map_err(Failure::usage)?;
        let replaced = self.conversation.has_draft(cx);
        ensure!(
            replace || !replaced,
            Failure::denied(if pressed {
                "Chat has an unsent draft."
            } else {
                "Chat has an unsent draft. Add --replace to put this text in its place."
            })
        );
        let editor = self.conversation.editor.clone();
        // The next Enter would send what the user has not seen, also from an
        // empty message or right after a return to this window.
        ensure!(
            pressed || !editor.read(cx).focus.is_focused(w),
            Failure::denied(
                "The keyboard is in the message of this Chat, so Enter could send a draft that nobody has read. Move the keyboard to another pane first."
            )
        );
        ensure!(
            !replaced || editor.read(cx).can_undo_replacement(&text),
            Failure::denied("Undo cannot restore this draft. Copy and clear it in Chat first.")
        );
        editor.update(cx, |draft, cx| draft.transform(&text, cx));
        self.conversation.refilled = true;
        w.notify_text_input_changed(&editor.read(cx).focus);
        if let Some(feed) = &mut self.feed {
            feed.draft = true;
        }
        // The keyboard stays, or the next Enter would send what nobody has read.
        self.show_draft(true, None, cx);
        cx.notify();
        Ok(replaced)
    }
}

impl Tabs {
    fn agent_pane(&self, order: &Order) -> Result<(u64, u64, Entity<Client>)> {
        let session = order.session()?;
        let missing = || {
            Failure::missing(format!(
                "No pane of this window shows session {session}. See agent list."
            ))
        };
        let pane = order.pane().map_err(|_| missing())?;
        let page = self.terminal_in(pane).ok_or_else(missing)?;
        Ok((session, pane, page.clone()))
    }

    pub(super) fn draft_command(
        &self,
        text: &str,
        replace: bool,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let (session, pane, page) = self.agent_pane(order)?;
        // Input of a plugin to a terminal asks each time, with the whole text.
        let pressed = order.call.plugin.is_some();
        let replaced = page.update(cx, |page, cx| page.put_draft(text, replace, pressed, w, cx))?;
        Answer::now(Drafted {
            session,
            pane,
            replaced,
        })
    }

    pub(super) fn view_command(
        &mut self,
        view: Option<View>,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let (session, pane, page) = self.agent_pane(order)?;
        let next = match view {
            Some(view) => page.read(cx).needs_switch(view, cx)?.then_some(view),
            None => None,
        };
        // Without the keyboard, no key for the old view can be on its way.
        let typing = order.focus && w.is_window_active();
        if order.focus {
            self.check_free(cx)?;
            self.select_view(pane, w, cx);
            w.activate_window();
        } else if next.is_some() {
            let selected = self.active_page().is_some_and(|(key, _)| *key == pane);
            ensure!(
                !selected || self.focused_tool(w, cx).is_some(),
                Failure::usage(
                    "Add --focus to switch the pane with the keyboard, because typed text would reach another place otherwise."
                )
            );
        }
        if let Some(next) = next {
            page.update(cx, |page, cx| {
                let gate = page.ime.outside_switch(typing);
                page.quiet = !order.focus;
                page.show_as(next, gate, w, cx);
            });
        }
        let work = cx.spawn_in(w, async move |_, cx| {
            let ready = |page: &Client, _: &App| {
                page.ime_check.is_none()
                    && !matches!(page.mode, Mode::Chat(Projection::Resolving { .. }))
            };
            let settled = settle(&page, ready, cx).await;
            page.update(cx, |page, _| {
                page.quiet = false;
                let pending = page.handoff.is_some() || !settled?;
                let shown = page.shown();
                ensure!(
                    pending || view.is_none_or(|view| view == shown),
                    failed("The view did not change. The pane shows the reason.")
                );
                let mut names = View::NAMES.iter();
                Ok(Shown {
                    session,
                    pane,
                    view: names.find(|(v, _)| *v == shown).unwrap().1.into(),
                    pending,
                })
            })
        });
        // The end of the caller must not leave the pane half switched.
        Answer::later(Self::settle(work, cx), cx)
    }
}
