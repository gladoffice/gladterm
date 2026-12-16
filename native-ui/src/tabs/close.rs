//! Closing a view releases its attachment. Only the Sessions panel can end a PTY.
use super::{Client, Close, Group, Mode, Panel, Route, Tabs, layout::Tile, wire};
use crate::i18n::{msg, tr};
use gpui::{Context, Div, Entity, FontWeight, Window, div, prelude::*, px, rgb};
use std::collections::HashSet;

pub(super) struct KeptDraft {
    instance: String,
    text: String,
}

pub(super) struct Detach {
    keys: HashSet<u64>,
    heading: String,
    pub drafts: usize,
}

impl Tile {
    fn collect_keys(&self, keys: &mut HashSet<u64>) {
        match self {
            Self::Pane(id) => {
                keys.insert(*id);
            }
            Self::Split { panes, .. } => {
                for child in panes.iter() {
                    child.collect_keys(keys);
                }
            }
        }
    }
}

impl Tabs {
    pub(super) fn kept_draft(&self, route: &Route, instance: &str, id: u64) -> bool {
        *route == self.primary
            && self
                .kept_drafts
                .get(&id)
                .is_some_and(|d| d.instance == instance)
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
            && !page.observe
            && !matches!(page.mode, Mode::Disconnected)
            && page.frame.exit.is_none()
            && page.chat.as_ref().is_some_and(|chat| !chat.sending)
            && page.plugins.as_ref().is_some_and(|s| s.plugin == "events")
    }

    pub(super) fn restore_draft(&mut self, client: &Entity<Client>, cx: &mut Context<Self>) {
        let page = client.read(cx);
        let id = page.view.id;
        if !self.kept_draft(&page.route, &page.view.instance, id) {
            return;
        }
        if page.frame.exit.is_some() {
            self.kept_drafts.remove(&id);
        } else if self.controlled_chat(page) && !page.reader.has_draft(cx) {
            let draft = self.kept_drafts.remove(&id).unwrap();
            let editor = page.reader.editor.clone();
            editor.update(cx, |editor, cx| editor.set_text(draft.text, cx));
        }
    }

    // A group close can only offer Keep if every affected draft can be recovered.
    fn can_keep(&self, request: &Detach, cx: &Context<Self>) -> bool {
        request.drafts > 0
            && self.pages.iter().all(|(key, client)| {
                let page = client.read(cx);
                !request.keys.contains(key)
                    || !page.reader.has_draft(cx)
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
        for (key, client) in &self.pages {
            let page = client.read(cx);
            if request.keys.contains(key) && page.reader.has_draft(cx) {
                self.kept_drafts.insert(
                    page.view.id,
                    KeptDraft {
                        instance: page.view.instance.clone(),
                        text: page.reader.editor.read(cx).text().to_owned(),
                    },
                );
            }
        }
        let keys = request.keys.clone();
        self.detach_pages(&keys, w, cx);
    }

    pub(super) fn request_close(&mut self, target: Close, w: &mut Window, cx: &mut Context<Self>) {
        let tabs: Vec<_> = match target {
            Close::Pane(_) => vec![],
            Close::Tab(i) => vec![i],
            Close::Others(i) => (0..self.groups.len()).filter(|&j| j != i).collect(),
            Close::Right(i) => (i + 1..self.groups.len()).collect(),
        };
        let mut keys = HashSet::new();
        if let Close::Pane(key) = target {
            keys.insert(key);
        }
        for &i in &tabs {
            self.groups[i].tree.collect_keys(&mut keys);
        }
        let drafts = self
            .pages
            .iter()
            .filter(|(key, page)| keys.contains(key) && page.read(cx).reader.has_draft(cx))
            .count();
        if drafts == 0 && tabs.len() < 2 {
            return self.detach_pages(&keys, w, cx);
        }
        let heading = match target {
            Close::Pane(key) => {
                let page = self.pages[self.index(key)].1.read(cx);
                let mut title = msg("Session {}", &[&page.view.id]);
                if let Some(host) = page.route.host() {
                    title.push_str(" · ");
                    title.push_str(&host.target);
                }
                msg("Close “{}”?", &[&title])
            }
            _ if tabs.len() == 1 => msg("Close “{}”?", &[&self.tab_title(tabs[0], cx)]),
            _ => msg("Close {} tabs?", &[&tabs.len()]),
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

    fn detach_pages(&mut self, keys: &HashSet<u64>, w: &mut Window, cx: &mut Context<Self>) {
        self.remove_pages(keys, w, cx);
        if self.pages.is_empty() {
            self.browse(w, cx);
        } else {
            self.show(w, cx);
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
        let active = self.pages[self.current].0;
        let selected = self.groups[self.group].selected;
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
        if self.docks.yazi.is_some_and(|id| keys.contains(&id)) {
            self.docks.remove_yazi();
        }
        self.last_tab = self.last_tab.filter(|id| !keys.contains(id));
        self.zoomed = self.zoomed.filter(|id| !keys.contains(id));
        let mut keep = self.pages.iter().map(|p| p.0).collect();
        self.groups = self
            .groups
            .drain(..)
            .filter_map(|g| g.retain(&mut keep))
            .collect();
        if self.pages.is_empty() {
            self.current = 0;
            self.group = 0;
            self.geometry = Default::default();
            self.board = None;
            return;
        }
        if self.groups.is_empty() {
            // Detaching the last normal pane promotes the live Yazi pane.
            self.docks.remove_yazi();
            self.groups.push(Group::new(self.pages[0].0));
        }
        self.group = self
            .groups
            .iter()
            .position(|g| g.selected == selected)
            .unwrap_or_else(|| self.group.min(self.groups.len() - 1));
        self.current = self.index(if keys.contains(&active) {
            self.groups[self.group].selected
        } else {
            active
        });
        if !self.can_zoom() {
            self.zoomed = None;
        }
    }

    pub(super) fn render_detach(&self, panel: &Panel, card: Div, cx: &Context<Self>) -> Div {
        let (heading, drafts) = match panel {
            Panel::Detach(request) => (request.heading.clone(), request.drafts),
            Panel::DiscardWindow(count) => (tr("Close window?").to_owned(), *count),
            _ => unreachable!(),
        };
        let ui = crate::theme::Theme::get(cx).ui();
        let discard = drafts > 0;
        let keep = matches!(panel, Panel::Detach(request) if self.can_keep(request, cx));
        let closing_with_kept =
            matches!(panel, Panel::DiscardWindow(_)) && !self.kept_drafts.is_empty();
        let button = |label: &'static str| {
            div()
                .id(label)
                .cursor_pointer()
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
                        .text_size(px(21.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(heading),
                )
                .child(Self::panel_close(cx)),
        )
        .when(discard && !closing_with_kept, |card| {
            card.child(if drafts == 1 {
                tr("One pane has a local draft.").to_owned()
            } else {
                msg("{} panes have local drafts.", &[&drafts])
            })
        })
        .child(if closing_with_kept {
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
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .items_center()
                .gap_3()
                .child(
                    button(if closing_with_kept { "Keep window open" } else if discard { "Keep editing" } else { "Cancel" })
                        .bg(rgb(ui.control))
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .on_click(cx.listener(|this, _, w, cx| this.show(w, cx))),
                )
                .when(keep, |actions| {
                    actions.child(
                        button(if drafts == 1 { "Keep draft & detach" } else { "Keep drafts & detach" })
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_color(rgb(ui.on_accent))
                            .bg(rgb(ui.accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover)))
                            .child(div().text_size(px(12.)).child("K"))
                            .on_click(cx.listener(|this, _, w, cx| this.keep_and_detach(w, cx))),
                    )
                })
                .child(
                    button(if closing_with_kept {
                        "Close window and discard"
                    } else if discard {
                        "Discard and close"
                    } else {
                        "Close tabs"
                    })
                    .when(discard, |s| {
                        s.text_color(rgb(0xffb2b5))
                            .bg(rgb(0x432733))
                            .hover(|s| s.bg(rgb(0x61313a)))
                    })
                    .when(!discard, |s| {
                        s.text_color(rgb(ui.on_accent))
                            .bg(rgb(ui.accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover)))
                    })
                    .on_click(cx.listener(|this, _, w, cx| match this.panel.take() {
                        Some(Panel::Detach(request)) => {
                            this.detach_pages(&request.keys, w, cx);
                        }
                        Some(Panel::DiscardWindow(_)) if this.save_before_close(w, cx) => {
                            w.remove_window();
                        }
                        _ => {}
                    })),
                ),
        )
    }
}
