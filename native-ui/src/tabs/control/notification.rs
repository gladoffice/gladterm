//! `gladterm notification`
use super::{Answer, Order};
use crate::{
    tabs::{Tabs, board::last_number, preview::Which},
    worker::caption,
};
use anyhow::{Result, ensure};
use gladterm_control::{
    commands::{
        Failure, Nothing,
        notification::{Added, Changed, InWindow, Notifications, TEXT, TITLE, Urgency},
    },
    permission::Level,
};
use gpui::{Context, Window};

impl Tabs {
    pub(super) fn notification_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::Show {
                title,
                text,
                urgency,
            } => {
                let text = text.filter(|text| !text.is_empty());
                for (name, value, max) in [
                    ("title", Some(&title), TITLE),
                    ("text", text.as_ref(), TEXT),
                ] {
                    if value.is_some_and(|value| !caption(value, max)) {
                        return Err(Failure::usage(format!(
                            "Use a {name} of one line with 1–{max} printable characters."
                        ))
                        .into());
                    }
                }
                let pane = order.pane()?;
                let instance = order.instance.clone();
                let caller = self.caller(order, cx)?;
                let work = cx.spawn_in(w, async move |tabs, cx| {
                    let caller = caller.await?;
                    tabs.update_in(cx, |tabs, w, cx| {
                        if let Some(instance) = &instance {
                            tabs.check_instance(instance)?;
                        }
                        if tabs.tab_with(pane).is_none() {
                            return Err(Failure::missing("The pane was closed.").into());
                        }
                        let content = (title, text, urgency.unwrap_or(Urgency::Normal));
                        let (id, window, system) = tabs
                            .add_message(caller, pane, content, false, w, cx)
                            .map_err(anyhow::Error::msg)?;
                        Ok(Added { id, window, system })
                    })?
                });
                Answer::later(work, cx)
            }
            InWindow::List {} => Answer::now(Notifications {
                window: order.window,
                notifications: self.notifications(cx),
                muted: self.muted(cx),
            }),
            InWindow::Open {} => {
                if order.focus {
                    w.activate_window();
                }
                let open = self.shows_popup(Which::Notifications);
                // A preview has no keyboard yet.
                if !open || order.focus && self.view_menu.is_none() {
                    self.check_free(cx)?;
                    // It would take the keyboard from the + menu and give it to
                    // the terminal.
                    ensure!(
                        order.focus || !self.launcher_has_keyboard(),
                        Self::MENU_OPEN
                    );
                    if order.focus {
                        self.open_popup(Which::Notifications, true, w, cx);
                    } else {
                        self.show_preview(Which::Notifications, w, cx);
                    }
                }
                Answer::now(Nothing)
            }
            InWindow::MarkRead { ids } => {
                self.change_notifications(ids, order, Self::mark_notifications_read, w, cx)
            }
            InWindow::Clear { ids } => {
                self.change_notifications(ids, order, Self::clear_notifications, w, cx)
            }
            InWindow::Mute {} => self.set_muted(order, true, cx),
            InWindow::Unmute {} => self.set_muted(order, false, cx),
        }
    }

    /// Everybody may change what they sent. The rest belongs to the user.
    fn change_notifications(
        &mut self,
        ids: Vec<u64>,
        order: &Order,
        change: fn(&mut Self, &[u64], &mut Context<Self>) -> Vec<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let known = self.notifications(cx).iter().map(|e| e.id).collect();
        // A question must not cover notifications that arrive meanwhile.
        let ids = listed(ids, known, last_number()).map_err(|id| {
            Failure::missing(format!("No notification {id}. See notification list."))
        })?;
        if ids.is_empty() {
            return Answer::now(Changed {
                notifications: vec![],
            });
        }
        let caller = self.caller(order, cx)?;
        let order = order.clone();
        let work = cx.spawn_in(w, async move |tabs, cx| {
            let caller = caller.await?;
            let permit = tabs.update_in(cx, |tabs, w, cx| {
                if tabs.sent_by(caller.session, &ids) {
                    return Ok(None);
                }
                tabs.permit(&order, Level::Manage, None, w, cx).map(Some)
            })??;
            if let Some(permit) = permit {
                permit.await?;
            }
            tabs.update(cx, |tabs, cx| {
                let notifications = change(tabs, &ids, cx);
                cx.notify();
                Changed { notifications }
            })
        });
        Answer::later(work, cx)
    }

    fn set_muted(&mut self, order: &Order, mute: bool, cx: &mut Context<Self>) -> Result<Answer> {
        if !self.mute(order.pane()?, mute, cx) {
            return Err(Failure::missing("This pane has no local terminal.").into());
        }
        cx.notify();
        Answer::now(Nothing)
    }
}

/// Those of the notifications that are still in the list, all without `ids`. The
/// error is a number that no notification ever had.
fn listed(ids: Vec<u64>, known: Vec<u64>, last: u64) -> Result<Vec<u64>, u64> {
    if ids.is_empty() {
        return Ok(known);
    }
    if let Some(&id) = ids.iter().find(|id| !(1..=last).contains(*id)) {
        return Err(id);
    }
    Ok(ids.into_iter().filter(|id| known.contains(id)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbers_that_never_existed_are_refused() {
        let known = || vec![9, 7, 4];
        assert_eq!(listed(vec![], known(), 9), Ok(known()));
        // The user has read 5 meanwhile.
        assert_eq!(listed(vec![5, 7], known(), 9), Ok(vec![7]));
        assert_eq!(listed(vec![5], known(), 9), Ok(vec![]));
        assert_eq!(listed(vec![7, 10], known(), 9), Err(10));
        assert_eq!(listed(vec![0], known(), 9), Err(0));
    }
}
