//! Commands that open or move panes wait for each other instead of failing.
use crate::tabs::{Mode, Panel, Tabs};
use anyhow::{Result, anyhow};
use async_channel::{Receiver, Sender};
use futures_lite::future;
use gladterm_control::commands::{Code, Failure};
use gpui::{App, AppContext, AsyncWindowContext, Context, WeakEntity, Window};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

/// First come, first served.
#[derive(Clone, Default)]
pub(in crate::tabs) struct Queue(Rc<RefCell<VecDeque<Sender<()>>>>);

/// A place in the queue. The next one follows when it drops.
pub(in crate::tabs) struct Turn {
    queue: Queue,
    own: Sender<()>,
    ready: Receiver<()>,
}

impl Queue {
    pub(in crate::tabs) fn enter(&self) -> Turn {
        let (own, ready) = async_channel::bounded(1);
        self.0.borrow_mut().push_back(own.clone());
        self.wake();
        Turn {
            queue: self.clone(),
            own,
            ready,
        }
    }

    fn wake(&self) {
        if let Some(first) = self.0.borrow().front() {
            // It is full if this one was already told.
            let _ = first.try_send(());
        }
    }
}

impl Turn {
    pub(in crate::tabs) async fn wait(&self) {
        // The turn holds a sender, so this cannot fail.
        let _ = self.ready.recv().await;
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut queue = self.queue.0.borrow_mut();
        queue.retain(|other| !other.same_channel(&self.own));
        drop(queue);
        self.queue.wake();
    }
}

const PATIENCE: Duration = Duration::from_secs(10);

/// Why the tabs cannot change now.
enum Obstacle {
    /// It ends by itself or with the next key.
    Passing(&'static str),
    Dialog,
}

impl Tabs {
    fn obstacle(&self, cx: &App) -> Option<Obstacle> {
        if matches!(self.panel, Some(Panel::Busy | Panel::CheckingClose { .. })) {
            return Some(Obstacle::Passing(
                "The window is still opening or closing a pane.",
            ));
        }
        if self.panel.is_some() || self.dialog.is_some() {
            return Some(Obstacle::Dialog);
        }
        // The entries of a tab menu refer to positions of tabs.
        if self.view_menu.is_some() || self.input_menu.is_some() {
            return Some(Obstacle::Passing("The window shows a menu."));
        }
        if self.drag.is_some() || cx.has_active_drag() {
            return Some(Obstacle::Passing("The user is dragging something."));
        }
        if self.can_move_view(cx) {
            return None;
        }
        let review = self
            .active_page()
            .is_some_and(|(_, page)| matches!(page.read(cx).mode, Mode::Review { .. }));
        Some(if review {
            Obstacle::Dialog
        } else {
            Obstacle::Passing("The user is entering text in the active pane.")
        })
    }

    /// Fail unless the tabs can change now.
    pub(super) fn free(&self, _: &Window, cx: &App) -> Result<()> {
        match self.obstacle(cx) {
            None => Ok(()),
            Some(Obstacle::Passing(reason)) => Err(anyhow!("{reason} Try again.")),
            Some(Obstacle::Dialog) => Err(anyhow!(
                "The window shows a dialog. Ask the user to answer it and try again."
            )),
        }
    }
}

/// Change the tabs as soon as nothing else changes them. The check and the
/// change happen in one step.
pub(super) async fn when_free<T>(
    this: &WeakEntity<Tabs>,
    cx: &mut AsyncWindowContext,
    work: impl FnOnce(&mut Tabs, &mut Window, &mut Context<Tabs>) -> Result<T>,
) -> Result<T> {
    let mut work = Some(work);
    let mut limit = None;
    let mut watch = None;
    loop {
        let expired = limit.as_ref().is_some_and(gpui::Task::is_ready);
        let done = this.update_in(cx, |tabs, w, cx| {
            if matches!(tabs.obstacle(cx), Some(Obstacle::Passing(_))) && !expired {
                return Ok(None);
            }
            tabs.free(w, cx).map_err(|e| {
                if expired {
                    Failure::new(Code::Timeout, e.to_string()).into()
                } else {
                    e
                }
            })?;
            work.take().unwrap()(tabs, w, cx).map(Some)
        })??;
        if let Some(done) = done {
            return Ok(done);
        }
        // The window reports each change of its state. A drag can end silently,
        // and then the time limit checks again.
        let (_, changes) = watch.get_or_insert_with(|| {
            let (tx, rx) = async_channel::bounded(1);
            let subscription = this.update(cx, |_, cx| {
                cx.observe_self(move |_, _| {
                    let _ = tx.try_send(());
                })
            });
            (subscription, rx)
        });
        let limit = limit.get_or_insert_with(|| {
            cx.background_spawn(async {
                async_io::Timer::after(PATIENCE).await;
            })
        });
        future::or(
            async {
                let _ = changes.recv().await;
            },
            limit,
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(turn: &Turn) -> bool {
        future::block_on(future::poll_once(turn.wait())).is_some()
    }

    #[test]
    fn turns_come_in_order_and_a_canceled_one_is_skipped() {
        let queue = Queue::default();
        let first = queue.enter();
        let second = queue.enter();
        let third = queue.enter();
        assert!(!ready(&second) && !ready(&third));
        assert!(ready(&first));
        drop(second);
        assert!(!ready(&third), "the first still works");
        drop(first);
        assert!(ready(&third));
        drop(third);
        assert!(ready(&queue.enter()));
    }
}
