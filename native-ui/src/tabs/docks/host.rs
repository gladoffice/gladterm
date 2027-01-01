//! The view of files on the host of an SSH session.
use super::{HostView, Item, Tabs};
use crate::{tabs::Route, views::host::Location};
use gpui::{App, Context, Entity, Window, prelude::*};
use std::sync::Arc;

impl Tabs {
    pub(in crate::tabs) fn view_of_host(&self, host: &str) -> Option<&Item> {
        let shows = |item: &&Item| matches!(item, Item::Host(_, name) if **name == *host);
        self.items().find(shows)
    }

    pub(in crate::tabs) fn host_item(&self, view: &Entity<HostView>) -> Option<Item> {
        let (id, _) = self.docks.hosts.iter().find(|(_, other)| *other == view)?;
        let shows = |item: &&Item| matches!(item, Item::Host(other, _) if other == id);
        self.items().find(shows).cloned()
    }

    /// The views among these with unsaved text. No other view keeps it.
    pub(in crate::tabs) fn unsaved_hosts<'a>(
        &self,
        items: impl IntoIterator<Item = &'a Item>,
        cx: &App,
    ) -> Vec<Entity<HostView>> {
        let views = items.into_iter().filter_map(|item| match item {
            Item::Host(id, _) => self.docks.hosts.get(id),
            _ => None,
        });
        let views = views.filter(|view| view.read(cx).protected(cx));
        views.cloned().collect()
    }

    /// The view of a host that has the keyboard.
    pub(in crate::tabs) fn focused_host(&self, w: &Window, cx: &App) -> Option<Entity<HostView>> {
        let item = self.focused_tool(w, cx)?;
        self.docks.hosts.get(&item.id()).cloned()
    }

    /// Show the project of the terminal in front.
    pub(in crate::tabs) fn files_on_host(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_host(w, cx, |view, route, instance, id, cx| {
            view.show_session(route, instance, id, cx);
        });
    }

    /// Show a file that the terminal in front names.
    pub(in crate::tabs) fn location_on_host(
        &mut self,
        place: Location,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_host(w, cx, |view, route, instance, id, cx| {
            view.show_location(route, instance, id, place, cx);
        });
    }

    /// A window has one view for each host.
    fn show_host(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        show: impl FnOnce(&mut HostView, Route, String, u64, &mut Context<HostView>),
    ) {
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
            show(view, route, instance, id, cx);
        });
        self.open_tool(item, w, cx);
    }
}
