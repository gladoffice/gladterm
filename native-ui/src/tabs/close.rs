//! Closing a view releases its attachment. Only the Sessions panel can end a PTY.
use super::{Close, Group, Panel, Tabs, layout::Tile};
use crate::i18n::{msg, tr};
use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, rgb};
use std::collections::HashSet;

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
        let button = |label: &'static str| {
            div()
                .id(label)
                .cursor_pointer()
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
        .when(discard, |card| {
            card.child(if drafts == 1 {
                tr("One pane has a local draft.").to_owned()
            } else {
                msg("{} panes have local drafts.", &[&drafts])
            })
        })
        .child(tr(if discard {
            "Draft text will be lost. Background sessions stay open."
        } else {
            "Sessions stay open. Choose Sessions to reattach them."
        }))
        .child(
            div()
                .flex()
                .justify_end()
                .items_center()
                .gap_3()
                .child(
                    button(if discard { "Keep editing" } else { "Cancel" })
                        .bg(rgb(ui.control))
                        .hover(|s| s.bg(rgb(ui.hover)))
                        .on_click(cx.listener(|this, _, w, cx| this.show(w, cx))),
                )
                .child(
                    button(if discard {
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
