//! The view of files on the host of an SSH session.
use super::{HostView, Item, Tabs};
use gpui::{App, Context, Entity, Window, prelude::*};
use std::sync::Arc;

impl Tabs {
    pub(in crate::tabs) fn view_of_host(&self, host: &str) -> Option<&Item> {
        let shows = |item: &&Item| matches!(item, Item::Host(_, name) if **name == *host);
        self.items().find(shows)
    }

    /// The view of a host that has the keyboard.
    pub(in crate::tabs) fn focused_host(&self, w: &Window, cx: &App) -> Option<Entity<HostView>> {
        let item = self.focused_tool(w, cx)?;
        self.docks.hosts.get(&item.id()).cloned()
    }

    /// Show the project of the terminal in front. A window has one such view for
    /// each host.
    pub(in crate::tabs) fn files_on_host(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, page)) = self.active_page() else {
            return;
        };
        let page = page.read(cx);
        let (route, instance, id) = (page.route.clone(), page.view.instance.clone(), page.view.id);
        let Some(host) = route.host().map(|host| Arc::<str>::from(&*host.target)) else {
            return;
        };
        let item = match self.view_of_host(&host).cloned() {
            Some(item) => item,
            None => {
                let item = Item::Host(0, host.clone()).fresh();
                let view = cx.new(|cx| HostView::new(route.clone(), host, cx));
                self.docks.hosts.insert(item.id(), view);
                item
            }
        };
        self.docks.hosts[&item.id()].update(cx, |view, cx| {
            view.show_session(route, instance, id, cx);
        });
        self.open_tool(item, w, cx);
    }
}
