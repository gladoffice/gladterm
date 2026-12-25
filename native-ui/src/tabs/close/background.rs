//! Detached local sessions are offered only when the last workspace closes.
use super::{HashSet, Tabs, entry_name, wire};
use gpui::{AppContext, Context, Task};

pub(super) struct Background {
    pub instance: String,
    pub ids: Vec<u64>,
    /// What the question calls them, in the same order.
    pub labels: Vec<String>,
    pub busy: Vec<(String, Option<wire::Foreground>)>,
}

impl Tabs {
    pub(super) fn check_background(&self, cx: &Context<Self>) -> Option<Task<Option<Background>>> {
        // Explicit sockets may be forwarded. Never enumerate remote sessions on exit.
        if self.control.is_none()
            || self.primary.host().is_some()
            || cx
                .windows()
                .iter()
                .filter_map(|h| h.downcast::<Tabs>())
                .count()
                > 1
        {
            return None;
        }
        let path = self.primary.path().to_owned();
        let instance = self.primary_instance.clone();
        let open: HashSet<_> = self
            .pages
            .iter()
            .filter_map(|(_, page)| {
                let page = page.read(cx);
                (page.route == self.primary).then_some(page.view.id)
            })
            .collect();
        Some(cx.background_spawn(async move {
            let mut list = wire::SessionList::named(&path).await.ok()?;
            if instance.is_some_and(|s| s != list.instance) {
                return None;
            }
            let candidates: Vec<_> = list
                .entries
                .iter()
                .filter(|s| !s.controlled && s.exit.is_none() && !open.contains(&s.id))
                .map(|s| (s.id, entry_name(s)))
                .collect();
            // The profile's window registry also sees independently launched processes.
            if candidates.is_empty() || gladterm_control::Client::windows().ok()?.len() != 1 {
                return None;
            }
            let mut ids = Vec::new();
            let mut labels = Vec::new();
            let mut busy = Vec::new();
            for (id, label) in candidates {
                let reply = list.check_idle(id).await.ok();
                if reply.as_ref().is_some_and(|r| r.exit.is_some()) {
                    continue;
                }
                if !reply.as_ref().is_some_and(|r| r.idle_shell) {
                    busy.push((label.clone(), reply.and_then(|r| r.target)));
                }
                ids.push(id);
                labels.push(label);
            }
            (!ids.is_empty()).then_some(Background {
                instance: list.instance,
                ids,
                labels,
                busy,
            })
        }))
    }
}
