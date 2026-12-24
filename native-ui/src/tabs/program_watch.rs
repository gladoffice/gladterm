//! When to ask the service for the foreground program of the active terminal.
//! A quiet terminal rarely changes it, so ask less often until something happens.
use async_channel::{Receiver, Sender};
use gpui::Task;
use std::time::Duration;

const QUICK: Duration = Duration::from_millis(500);
const CALM: Duration = Duration::from_secs(2);
/// Equal answers before the terminal counts as quiet.
const SETTLED: u8 = 4;

pub(crate) struct ProgramWatch {
    activity: Sender<()>,
    _task: Task<()>,
}

impl ProgramWatch {
    pub(super) fn new(start: impl FnOnce(Pace) -> Task<()>) -> Self {
        let (activity, receiver) = async_channel::bounded(1);
        let pace = Pace {
            activity: receiver,
            same: 0,
        };
        Self {
            activity,
            _task: start(pace),
        }
    }

    /// Output, input, focus or a visible window. Never waits.
    pub(super) fn activity(&self) {
        let _ = self.activity.try_send(());
    }
}

pub(super) struct Pace {
    activity: Receiver<()>,
    same: u8,
}

impl Pace {
    /// Wait for the time of the next question.
    pub(super) async fn next(&mut self) {
        if self.same >= SETTLED {
            let woken =
                futures_lite::future::or(async { self.activity.recv().await.is_ok() }, async {
                    async_io::Timer::after(CALM).await;
                    false
                })
                .await;
            if !woken {
                return;
            }
            self.same = 0;
        }
        async_io::Timer::after(QUICK).await;
        if self.activity.try_recv().is_ok() {
            self.same = 0;
        }
    }

    /// Nobody can see an answer. Sleep without a timer.
    pub(super) async fn rest(&mut self) {
        let _ = self.activity.recv().await;
        self.same = 0;
    }

    pub(super) fn answered(&mut self, same: bool) {
        self.same = if same { self.same.saturating_add(1) } else { 0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_lite::future::{block_on, poll_once};

    #[test]
    fn a_quiet_terminal_is_asked_less_often_until_something_happens() {
        let (activity, receiver) = async_channel::bounded(1);
        let mut pace = Pace {
            activity: receiver,
            same: 0,
        };
        for _ in 0..SETTLED {
            assert!(pace.same < SETTLED);
            pace.answered(true);
        }
        assert_eq!(pace.same, SETTLED);
        // Output ends the long wait. It never adds up to more than one signal.
        for _ in 0..3 {
            let _ = activity.try_send(());
        }
        block_on(pace.next());
        assert_eq!(pace.same, 0);
        pace.answered(true);
        pace.answered(false);
        assert_eq!(pace.same, 0);
        // Output while the rhythm is quick keeps it quick.
        pace.same = SETTLED - 1;
        activity.try_send(()).unwrap();
        block_on(pace.next());
        assert_eq!(pace.same, 0);
    }

    #[test]
    fn a_hidden_window_waits_without_a_timer() {
        let (activity, receiver) = async_channel::bounded(1);
        let mut pace = Pace {
            activity: receiver,
            same: SETTLED,
        };
        assert!(block_on(poll_once(pace.rest())).is_none());
        activity.try_send(()).unwrap();
        block_on(pace.rest());
        assert_eq!(pace.same, 0);
    }
}
