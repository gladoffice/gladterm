//! Changes in a window, for `events` and for commands that wait. Nothing is
//! built or sent while nobody listens.
use crate::tabs::Tabs;
use async_channel::{Receiver, Sender};
use serde_json::Value;
use std::cell::RefCell;

/// A name such as `tab.opened` and its JSON fields.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(in crate::tabs) struct Change {
    pub name: &'static str,
    pub data: Value,
}

#[derive(Default)]
pub(in crate::tabs) struct Changes(RefCell<Vec<Sender<Change>>>);

/// A listener this far behind loses its connection instead of using memory.
const BACKLOG: usize = 4096;

#[allow(dead_code)]
impl Tabs {
    /// Follow the changes of this window. Dropping the receiver ends it.
    pub(in crate::tabs) fn watch_changes(&self) -> Receiver<Change> {
        let (tx, rx) = async_channel::bounded(BACKLOG);
        self.changes.0.borrow_mut().push(tx);
        rx
    }

    /// Report a change. `data` runs only if somebody listens.
    pub(in crate::tabs) fn changed(&self, name: &'static str, data: impl FnOnce() -> Value) {
        let mut listeners = self.changes.0.borrow_mut();
        listeners.retain(|listener| !listener.is_closed());
        if listeners.is_empty() {
            return;
        }
        let change = Change { name, data: data() };
        listeners.retain(|listener| listener.try_send(change.clone()).is_ok());
    }
}
