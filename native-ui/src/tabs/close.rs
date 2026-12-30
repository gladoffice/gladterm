//! Explicit detach never ends a session.
mod background;
mod choice;
mod end;
use super::{
    Client, Close, Drag, Mode, Panel, Route, Tabs,
    docks::Item,
    layout::Group,
    panel::entry_name,
    session_title,
    toolbar::Content,
    unsaved::{Going, Work},
    wire,
};
use crate::{
    Handoff,
    button::{first_stop, stop},
    i18n::{msg, tr},
};
pub(super) use choice::Choice;
use choice::Scope;
pub(super) use end::all_ended;
use gpui::{Context, Div, Entity, FontWeight, Subscription, Window, div, prelude::*, rgb};
use std::collections::HashSet;

pub(super) struct KeptDraft {
    instance: String,
    text: String,
    // A shell can run another agent by the time the session is reattached.
    reader: String,
    agent: String,
    // Held while the attached session has no Chat ready for the draft.
    waiting: Option<Subscription>,
}

#[derive(Clone, Copy)]
enum Target {
    Pane(u64),
    Detach(u64),
    EndTab,
    Tabs,
}

// A save or discard prompt can outlive a neighboring tab. Only continue
// when the original panes still make up whole tabs.
fn closing_tabs(groups: &[Group], keys: &HashSet<u64>) -> Option<Vec<usize>> {
    let mut tabs = Vec::new();
    let mut found = 0;
    for (i, group) in groups.iter().enumerate() {
        if keys.contains(&group.selected) {
            let mut whole = true;
            group.tree.for_each_pane(&mut |key| {
                whole &= keys.contains(&key);
                found += 1;
            });
            if !whole {
                return None;
            }
            tabs.push(i);
        }
    }
    (found == keys.len() && found > 0).then_some(tabs)
}

#[test]
fn closing_tabs_follow_their_panes_across_a_prompt() {
    let mut groups = vec![Group::new(1), Group::new(2), Group::new(4)];
    groups[1].tree.stack(2, 3);
    let keys = HashSet::from([2, 3]);
    groups.remove(0);
    assert_eq!(closing_tabs(&groups, &keys), Some(vec![0]));
    assert_eq!(closing_tabs(&groups, &HashSet::from([2])), None);
    groups.remove(0);
    assert_eq!(closing_tabs(&groups, &keys), None);
}

enum Heading {
    /// One session. Its name can still arrive while the question is open.
    Session(u64),
    Text(String),
}

pub(super) struct Detach {
    keys: HashSet<u64>,
    heading: Heading,
    pub drafts: Vec<Work>,
}

impl KeptDraft {
    pub fn text(&self) -> &str {
        &self.text
    }
}

fn session_label(page: &Client) -> String {
    let mut label = page.session_name();
    if let Some(host) = page.route.host() {
        label.push_str(" · ");
        label.push_str(&host.target);
    }
    label
}

impl Tabs {
    pub(in crate::tabs) fn review_sessions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let local = matches!(&self.panel, Some(Panel::ChooseClose(c)) if c.has_background());
        self.show(w, cx);
        let route = if local {
            self.primary.clone()
        } else {
            self.session_route(cx)
        };
        if self.session_ids().next().is_none() {
            for other in cx.windows().iter().filter_map(|h| h.downcast::<Tabs>()) {
                if other.window_id() == w.window_handle().window_id() {
                    continue;
                }
                let Ok(tabs) = other.read(cx) else { continue };
                if tabs.panel.is_none()
                    && tabs.dialog.is_none()
                    && tabs.session_ids().next().is_some()
                    && tabs
                        .sessions
                        .view
                        .as_ref()
                        .is_some_and(|s| s.route == route)
                    && other
                        .update(cx, |tabs, window, cx| {
                            tabs.open_tool(tabs.session_item(), window, cx);
                            window.activate_window();
                        })
                        .is_ok()
                {
                    return;
                }
            }
        }
        if self
            .sessions
            .view
            .as_ref()
            .is_some_and(|s| s.route == route)
        {
            self.open_tool(self.session_item(), w, cx);
        } else {
            self.browse_route(route, w, cx);
        }
    }

    fn review_button(&self, focused: bool, cx: &Context<Self>) -> gpui::Stateful<Div> {
        let ui = crate::theme::Theme::get(cx).ui();
        let shortcut = self.keys.label(gladterm_control::Action::Sessions);
        super::picker::control(ui, "show-sessions", tr("Show sessions"))
            .flex()
            .items_center()
            .gap_2()
            .mr_2()
            .border_2()
            .border_color(if focused {
                rgb(ui.accent)
            } else {
                gpui::rgba(0)
            })
            .when(focused, |s| s.aria_active_descendant())
            .child(crate::icon!("list-collapse", 16.))
            .child(tr("Show sessions"))
            .when(!shortcut.is_empty(), |s| {
                s.tooltip(super::toolbar::tip(shortcut))
            })
            .on_click(cx.listener(|tabs, _, w, cx| tabs.review_sessions(w, cx)))
    }

    pub(super) fn kept_draft(&self, instance: &str, id: u64) -> bool {
        self.kept_drafts
            .get(&id)
            .is_some_and(|d| d.instance == instance)
    }

    pub(super) fn forget_draft(&mut self, instance: &str, id: u64) {
        if self.kept_draft(instance, id) {
            self.kept_drafts.remove(&id);
        }
    }

    pub(super) fn prune_drafts(&mut self, route: &Route, list: &wire::SessionList) {
        if *route == self.primary {
            self.kept_drafts.retain(|id, draft| {
                draft.instance == list.instance
                    && list.entries.iter().any(|e| e.id == *id && e.exit.is_none())
            });
        }
    }

    fn controlled_chat(&self, page: &Client) -> bool {
        page.route == self.primary
            && !page.view.watching()
            && !matches!(page.mode, Mode::Disconnected)
            && page.frame.exit.is_none()
            && page.chat.as_ref().is_some_and(|chat| !chat.sending)
    }

    pub(super) fn restore_draft(&mut self, client: &Entity<Client>, cx: &mut Context<Self>) {
        self.insert_draft(client, cx);
        let page = client.read(cx);
        let id = page.view.id;
        if page.route != self.primary
            || !self.kept_draft(&page.view.instance, id)
            || page.conversation.has_draft(cx)
        {
            return;
        }
        let idle = page.chat.is_none() && !page.view.watching();
        // An agent can start, or open its Chat, long after the session attaches.
        let waiting = cx.observe(client, |tabs, client, cx| tabs.insert_draft(&client, cx));
        let draft = self.kept_drafts.get_mut(&id).unwrap();
        draft.waiting = Some(waiting);
        if idle {
            let notice = msg(
                "Draft for {} kept. Open an agent here to restore it.",
                &[&draft.agent],
            );
            client.update(cx, |page, cx| page.status(notice, cx));
        }
    }

    fn insert_draft(&mut self, client: &Entity<Client>, cx: &mut Context<Self>) {
        let page = client.read(cx);
        let id = page.view.id;
        if page.route != self.primary || !self.kept_draft(&page.view.instance, id) {
            return;
        }
        if page.frame.exit.is_some() {
            self.kept_drafts.remove(&id);
            return;
        }
        if page.conversation.has_draft(cx) {
            // The user started another message. Inserting the old one after they
            // send it could send both. Keep it for the next time this tab opens.
            self.kept_drafts.get_mut(&id).unwrap().waiting = None;
            return;
        }
        if !self.controlled_chat(page) || page.composing(cx) {
            return;
        }
        let same = page
            .feed
            .as_ref()
            .is_some_and(|feed| feed.plugin == self.kept_drafts[&id].reader);
        // Opening Chat replaces the status. Name the origin of a draft written
        // for another agent only after the first events, when the user can read it.
        let opened = page.in_chat()
            && page
                .chat
                .as_ref()
                .is_some_and(|chat| !chat.state.status.is_empty());
        if !same && !opened {
            return;
        }
        let editor = page.conversation.editor.clone();
        let draft = self.kept_drafts.remove(&id).unwrap();
        editor.update(cx, |editor, cx| editor.set_text(draft.text, cx));
        if !same {
            let notice = msg(
                "Draft restored from {}. Check it before sending.",
                &[&draft.agent],
            );
            client.update(cx, |page, cx| page.status(notice, cx));
        }
    }

    fn closing_sessions<'a>(
        &'a self,
        keys: &'a HashSet<u64>,
    ) -> impl Iterator<Item = &'a (u64, Entity<Client>)> {
        self.pages.iter().filter(move |(key, _)| keys.contains(key))
    }

    // A group close can only offer Keep if every affected draft can be recovered.
    fn can_keep(&self, request: &Detach, cx: &Context<Self>) -> bool {
        !request.drafts.is_empty() && self.can_keep_drafts(&request.keys, cx)
    }

    pub(super) fn can_keep_drafts(&self, keys: &HashSet<u64>, cx: &Context<Self>) -> bool {
        self.closing_sessions(keys).all(|(_, client)| {
            let page = client.read(cx);
            !page.conversation.has_draft(cx)
                || (self.controlled_chat(page)
                    && !page.composing(cx)
                    && !self.kept_drafts.contains_key(&page.view.id))
        })
    }

    pub(super) fn keep_and_detach(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Detach(request)) = &self.panel else {
            return;
        };
        if !self.can_keep(request, cx) {
            return;
        }
        let keys = request.keys.clone();
        self.keep_drafts(&keys, cx);
        self.agree_to_drafts(&keys, cx);
        self.detach_pages(&keys, w, cx);
    }

    pub(super) fn keep_drafts(&mut self, keys: &HashSet<u64>, cx: &Context<Self>) {
        for (key, client) in &self.pages {
            let page = client.read(cx);
            if keys.contains(key)
                && page.conversation.has_draft(cx)
                && let (Some(feed), Some(chat)) = (&page.feed, &page.chat)
            {
                self.kept_drafts.insert(
                    page.view.id,
                    KeptDraft {
                        instance: page.view.instance.clone(),
                        text: page.conversation.editor.read(cx).text().to_owned(),
                        reader: feed.plugin.clone(),
                        agent: chat.harness.title.clone(),
                        waiting: None,
                    },
                );
            }
        }
    }

    pub(super) fn request_close(&mut self, target: Close, w: &mut Window, cx: &mut Context<Self>) {
        let (target, tabs): (_, Vec<_>) = match target {
            Close::Pane(key) => (Target::Pane(key), vec![]),
            Close::Detach(key) => (Target::Detach(key), vec![]),
            Close::Tab(i) => (Target::Tabs, vec![i]),
            Close::EndTab(i) => (Target::EndTab, vec![i]),
            Close::Others(i) => (
                Target::Tabs,
                (0..self.groups.len()).filter(|&j| j != i).collect(),
            ),
            Close::Right(i) => (Target::Tabs, (i + 1..self.groups.len()).collect()),
        };
        let mut keys = HashSet::new();
        if let Target::Pane(key) | Target::Detach(key) = target {
            keys.insert(key);
        }
        for i in tabs {
            self.groups[i].tree.for_each_pane(&mut |id| {
                keys.insert(id);
            });
        }
        self.agreed.clear();
        self.close_panes(target, keys, w, cx);
    }

    fn close_panes(
        &mut self,
        target: Target,
        keys: HashSet<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (going, again) = (Going::Panes(keys.clone()), keys.clone());
        if self.answered(&going, w, cx, move |this, w, cx| {
            this.close_panes(target, again.clone(), w, cx)
        }) {
            self.close_after_editor(target, keys, w, cx);
        }
    }

    fn close_after_editor(
        &mut self,
        target: Target,
        keys: HashSet<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tabs = match target {
            Target::Pane(key) | Target::Detach(key) if self.tab_with(key).is_some() => vec![],
            Target::Pane(_) | Target::Detach(_) => return self.show(w, cx),
            Target::Tabs | Target::EndTab => {
                let Some(tabs) = closing_tabs(&self.groups, &keys) else {
                    return self.show(w, cx);
                };
                tabs
            }
        };
        if matches!(target, Target::EndTab) {
            self.learn_sessions(&keys, cx);
            return self.present(Panel::EndTab(keys), w, cx);
        }
        let drafts = self.unanswered_drafts(&Going::Panes(keys.clone()), cx);
        if drafts.is_empty() && matches!(target, Target::Detach(_)) {
            return self.detach_pages(&keys, w, cx);
        }
        if drafts.is_empty()
            && (tabs.len() < 2
                || cx.global::<crate::theme::Preferences>().close_tab
                    != crate::theme::ClosePolicy::Keep)
        {
            let scope = match target {
                Target::Pane(key)
                    if !self
                        .groups
                        .iter()
                        .any(|g| matches!(g.tree, super::layout::Tile::Pane(id) if id == key)) =>
                {
                    Scope::Pane
                }
                _ if tabs.len() > 1 => Scope::Tabs,
                _ => Scope::Tab,
            };
            self.close_with_policy(scope, keys, w, cx);
            return;
        }
        let heading = match target {
            Target::Pane(key) | Target::Detach(key) => {
                self.learn_sessions(&keys, cx);
                Heading::Session(key)
            }
            _ if tabs.len() == 1 => {
                Heading::Text(msg("Close “{}”?", &[&self.tab_title(tabs[0], cx)]))
            }
            _ => Heading::Text(msg("Close {} tabs?", &[&tabs.len()])),
        };
        self.present(
            Panel::Detach(Detach {
                keys,
                heading,
                drafts,
            }),
            w,
            cx,
        );
    }

    /// The last step of closing panes. Whether their sessions go on is settled.
    fn detach_pages(&mut self, keys: &HashSet<u64>, w: &mut Window, cx: &mut Context<Self>) {
        let (going, again) = (Going::Panes(keys.clone()), keys.clone());
        if !self.answered(&going, w, cx, move |tabs, w, cx| {
            tabs.detach_pages(&again, w, cx)
        }) {
            return;
        }
        let drafts = self.unanswered_drafts(&going, cx);
        if !drafts.is_empty() {
            let heading = match keys.iter().next() {
                Some(key) if keys.len() == 1 => Heading::Session(*key),
                _ => Heading::Text(tr("Close tabs").to_owned()),
            };
            let request = Detach {
                keys: keys.clone(),
                heading,
                drafts,
            };
            return self.present(Panel::Detach(request), w, cx);
        }
        self.remember_closed(keys, cx);
        self.remove_pages(keys, w, cx);
        self.finish_pending(None, w, cx);
    }

    /// An open menu or the dialog for a tab name means a tab by its position. Let
    /// it follow its tab, and close it only if that tab is gone.
    fn follow_tabs(
        &mut self,
        closed: &[usize],
        gone: &HashSet<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let moved = |i: usize| {
            let before = closed.iter().filter(|c| **c < i).count();
            (!closed.contains(&i)).then(|| i - before)
        };
        let mut lost = false;
        if let Some(Panel::Titles(titles)) = &mut self.panel {
            if let Some(i) = moved(titles.rename) {
                titles.rename = i;
            } else {
                self.panel = None;
                self.panel_return = None;
                lost = true;
            }
        }
        if let Some(menu) = &mut self.view_menu
            && let Content::Actions(actions) = &mut menu.content
        {
            let mut stays = true;
            actions.commands_mut(&mut |command| {
                if let Handoff::Tab(action) = command {
                    stays &= action.follow(&moved, gone);
                }
            });
            if !stays {
                lost |= menu.focus.is_focused(w);
                self.view_menu = None;
            }
        }
        if lost {
            w.focus(&self.nowhere, cx);
        }
        // The divider belongs to the visible tab.
        if matches!(self.drag, Some(Drag::Split(None, _))) {
            self.drag = None;
        }
        // An input method can hold back what the user chose in a menu.
        for (_, page) in &self.pages {
            if page.read(cx).handoff.is_none() {
                continue;
            }
            page.update(cx, |page, cx| {
                if let Some(Handoff::Tab(action)) = &mut page.handoff
                    && !action.follow(&moved, gone)
                {
                    page.handoff = None;
                    page.ime_check = None;
                    cx.notify();
                }
            });
        }
    }

    // Work in window keys throughout. Even a hidden tab can have the same PTY
    // number as the active one on a different host.
    pub(super) fn remove_pages(
        &mut self,
        keys: &HashSet<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for key in keys {
            self.changed("pane.closed", || serde_json::json!({"pane": key}));
            let item = self.tools.remove(key);
            self.resume.forget(item.as_ref());
            if let Some(Item::Plugin(name)) = item {
                self.docks.plugins.remove(&name);
            }
        }
        self.pages.retain(|(key, page)| {
            if !keys.contains(key) {
                return true;
            }
            if page.read(cx).area.is_some() {
                page.update(cx, |p, cx| p.hide(w, cx));
            }
            page.read(cx).view.detach();
            false
        });
        self.last_tab = self.last_tab.filter(|id| !keys.contains(id));
        self.zoomed = self.zoomed.filter(|id| !keys.contains(id));
        let mut keep = self
            .pages
            .iter()
            .map(|p| p.0)
            .chain(self.tools.keys().copied())
            .collect();
        let mut active = self.group;
        let mut closed = Vec::new();
        self.groups = self
            .groups
            .drain(..)
            .enumerate()
            .filter_map(|(i, group)| {
                let pane = group.selected;
                let remaining = group.retain(&mut keep);
                if remaining.is_none() {
                    closed.push((i + 1, pane));
                }
                if remaining.is_none() && i < self.group {
                    active -= 1;
                }
                remaining
            })
            .collect();
        let positions: Vec<_> = closed.iter().map(|(tab, _)| tab - 1).collect();
        self.follow_tabs(&positions, keys, w, cx);
        for (tab, pane) in closed {
            self.changed("tab.closed", || serde_json::json!({"tab":tab,"pane":pane}));
        }
        if self.groups.is_empty() {
            self.current = None;
            self.group = 0;
            self.sync_board(cx);
            // Sessions must not wait to show that they are free.
            self.look_now(cx);
            self.reflow(w, cx);
            return;
        }
        self.group = active.min(self.groups.len() - 1);
        let selected = self.groups[self.group].selected;
        self.current = self.pages.iter().position(|p| p.0 == selected);
        if !self.can_zoom() {
            self.zoomed = None;
        }
        self.reflow(w, cx);
    }

    pub(super) fn render_detach(&self, panel: &Panel, card: Div, cx: &Context<Self>) -> Div {
        let (heading, drafts) = match panel {
            Panel::Detach(request) => {
                let heading = match &request.heading {
                    Heading::Session(key) => {
                        let page = self.pages.iter().find(|(k, _)| k == key);
                        let name = page.map(|(_, page)| session_label(page.read(cx)));
                        msg("Close “{}”?", &[&name.unwrap_or_default()])
                    }
                    Heading::Text(text) => text.clone(),
                };
                (heading, request.drafts.len())
            }
            Panel::DiscardWindow(drafts) => {
                let heading = if self.quitting {
                    tr("Quit GladTerm")
                } else {
                    tr("Close window?")
                };
                (heading.to_owned(), drafts.len())
            }
            _ => unreachable!(),
        };
        let ui = crate::theme::Theme::get(cx).ui();
        let discard = drafts > 0;
        let keep = matches!(panel, Panel::Detach(request) if self.can_keep(request, cx));
        let closing_with_kept =
            matches!(panel, Panel::DiscardWindow(_)) && !self.kept_drafts.is_empty();
        let button = |label: &'static str| {
            crate::button::button(label, tr(label))
                .whitespace_nowrap()
                .rounded_md()
                .py_1()
                .px_3()
                .child(tr(label))
        };
        card.child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(crate::theme::ui_text(cx))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(crate::speech::text(heading)),
                )
                .child(stop(self.review_button(false, cx), cx).tab_index(1))
                .child(Self::panel_close(cx)),
        )
        .when(discard && !closing_with_kept, |card| {
            card.child(crate::speech::text(if drafts == 1 {
                tr("One pane has a local draft.").to_owned()
            } else {
                msg("{} panes have local drafts.", &[&drafts])
            }))
        })
        .child(crate::speech::text(if closing_with_kept {
            if drafts == 1 {
                tr("One draft kept for a detached session will be lost.").to_owned()
            } else {
                msg("{} drafts will be lost, including drafts kept for detached sessions.", &[&drafts])
            }
        } else if keep {
            tr(if drafts == 1 {
                "Reattach with control in this window to restore the draft. Closing the window discards it."
            } else {
                "Reattach with control in this window to restore the drafts. Closing the window discards them."
            }).to_owned()
        } else if discard {
            tr("Draft text will be lost. Background sessions stay open.").to_owned()
        } else {
            tr("Sessions stay open. Choose Sessions to reattach them.").to_owned()
        }))
        .child(
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .items_center()
                .gap_3()
                .child(
                    first_stop(button(if closing_with_kept { "Keep window open" } else if discard { "Keep editing" } else { "Cancel" }), &self.panel_first, cx)
                        .bg(rgb(ui.control))
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .on_click(cx.listener(|this, _, w, cx| this.dismiss_panel(w, cx))),
                )
                .when(keep, |actions| {
                    actions.child(
                        stop(button(if drafts == 1 { "Keep draft & detach" } else { "Keep drafts & detach" }), cx)
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_color(rgb(ui.on_accent))
                            .bg(rgb(ui.accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover)))
                            .child(div().text_size(crate::theme::ui_text(cx)).child("K"))
                            .on_click(cx.listener(|this, _, w, cx| this.keep_and_detach(w, cx))),
                    )
                })
                .child(
                    stop(
                        button(if closing_with_kept {
                            "Close window and discard"
                        } else if discard {
                            "Discard and close"
                        } else {
                            "Close tabs"
                        }),
                        cx,
                    )
                    .when(discard, |s| {
                        s.text_color(rgb(ui.error))
                            .bg(rgb(ui.danger))
                            .hover(|s| s.bg(rgb(ui.danger_hover)))
                    })
                    .when(!discard, |s| {
                        s.text_color(rgb(ui.on_accent))
                            .bg(rgb(ui.accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover)))
                    })
                    .on_click(cx.listener(|this, _, w, cx| match this.panel.take() {
                        Some(Panel::Detach(request)) => {
                            this.agreed.extend(request.drafts);
                            this.detach_pages(&request.keys, w, cx);
                        }
                        Some(Panel::DiscardWindow(drafts)) => {
                            this.agreed.extend(drafts);
                            if this.close_main_window(w, cx) {
                                w.remove_window();
                            }
                        }
                        _ => {}
                    })),
                ),
        )
    }
}
