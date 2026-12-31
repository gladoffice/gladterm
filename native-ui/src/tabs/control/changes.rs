//! Changes in a window, for `events` and for commands that wait. Nothing is
//! built or sent while nobody listens.
use crate::tabs::Tabs;
use async_channel::{Receiver, Sender};
use serde_json::Value;
use std::cell::RefCell;

/// A name such as `tab.renamed` and its JSON fields.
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

impl Changes {
    fn listeners(&self) -> std::cell::RefMut<'_, Vec<Sender<Change>>> {
        let mut listeners = self.0.borrow_mut();
        listeners.retain(|listener| !listener.is_closed());
        listeners
    }

    fn subscribe(&self) -> Receiver<Change> {
        let (tx, rx) = async_channel::bounded(BACKLOG);
        self.listeners().push(tx);
        rx
    }
}

impl Tabs {
    /// Follow the changes of this window. Dropping the receiver ends it.
    pub(in crate::tabs) fn watch_changes(&self) -> Receiver<Change> {
        self.changes.subscribe()
    }

    /// Report a change. `data` runs only if somebody listens.
    pub(in crate::tabs) fn changed(&self, name: &'static str, data: impl FnOnce() -> Value) {
        let mut listeners = self.changes.listeners();
        if listeners.is_empty() {
            return;
        }
        let change = Change { name, data: data() };
        listeners.retain(|listener| listener.try_send(change.clone()).is_ok());
    }
}

#[test]
fn quiet_window_releases_expired_listeners_on_subscribe() {
    let changes = Changes::default();
    let live = changes.subscribe();
    for _ in 0..8 {
        drop(changes.subscribe());
    }
    let next = changes.subscribe();
    assert_eq!(changes.0.borrow().len(), 2);
    assert!(!live.is_closed() && !next.is_closed());
}
