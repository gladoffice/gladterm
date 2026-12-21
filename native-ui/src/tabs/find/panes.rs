//! Local titles stay searchable even when a terminal is offline. The daemon
//! can enrich a pane with a session name and program, but never owns its focus.
use super::*;
use crate::tabs::titles::Header;

pub(super) struct Pane {
    pub key: u64,
    pub title: String,
    tab: usize,
    detail: String,
    source: Option<usize>,
}

impl Tabs {
    pub(super) fn find_sources(&self, cx: &Context<Self>) -> (Vec<Source>, Vec<Pane>) {
        let current = self
            .active_page()
            .or_else(|| self.pages.first())
            .map(|p| p.0);
        let mut sources = Vec::with_capacity(self.pages.len());
        let mut panes = Vec::new();
        for (tab, group) in self.groups.iter().enumerate() {
            let start = panes.len();
            group.tree.for_each_pane(&mut |key| {
                let header = self.view_header(key, cx);
                let source = if let Header::Terminal(page) = &header {
                    let i = sources.len();
                    sources.push(Source::new(
                        key,
                        page,
                        Some(key) == current,
                        group.name.as_deref(),
                    ));
                    Some(i)
                } else {
                    None
                };
                panes.push(Pane {
                    key,
                    tab,
                    source,
                    title: header.tab_title(group),
                    detail: if group.name.is_some() {
                        header.base_title()
                    } else {
                        String::new()
                    },
                });
                // A group-name match restores the selected split first, while
                // the scope picker keeps its original left-to-right order.
                if key == group.selected {
                    panes[start..].rotate_right(1);
                }
            });
        }
        (sources, panes)
    }

    pub(super) fn open_pane_hit(&mut self, key: u64, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Panel::Find(f)) = &self.panel
            && !f.input.read(cx).composing()
            && self.groups.iter().any(|g| g.tree.contains(key))
        {
            self.panel = None;
            self.select_view(key, w, cx);
        }
    }
}

impl Find {
    pub(super) fn pane_hits(&mut self) {
        let old_len = self.titles.len();
        let selected = self.titles.get(self.selected).copied();
        self.titles.clear();
        let query = self.query.as_str();
        if self.chat || self.options.quick_select || (query.is_empty() && self.scope != Scope::All)
        {
            return;
        }
        let lower = self.options.ignore_case.then(|| query.to_lowercase());
        let matches = |s: &str| {
            if s.is_empty() {
                false
            } else if self.options.regex {
                self.pattern.as_ref().is_some_and(|re| re.is_match(s))
            } else if let Some(lower) = &lower {
                s.to_lowercase().contains(lower)
            } else {
                s.contains(query)
            }
        };
        let current = self.sources.iter().find(|s| s.current);
        for (index, pane) in self.panes.iter().enumerate() {
            let source = pane.source.map(|i| &self.sources[i]);
            let included = match self.scope {
                Scope::All => true,
                Scope::Selected => source.is_some_and(|s| s.selected),
                Scope::Current => source.is_some_and(|s| s.current),
                Scope::Sessions => source
                    .zip(current)
                    .is_some_and(|(s, c)| s.instance == c.instance),
            };
            if included
                && (matches(&pane.title)
                    || matches(&pane.detail)
                    || source.is_some_and(|s| matches(&s.metadata)))
            {
                self.titles.push(index);
            }
        }
        // Searching for PTY 2 should not jump to PTY 12 on an earlier tab.
        if !self.options.regex
            && let Ok(id) = query.parse::<u64>()
        {
            self.titles.sort_by_key(|&i| {
                self.panes[i]
                    .source
                    .is_none_or(|j| self.sources[j].id != id)
            });
        }
        // A late list reply must not steal an output match the user chose.
        if self.navigated {
            self.selected = if let Some(index) = selected {
                self.titles
                    .iter()
                    .position(|&i| i == index)
                    .unwrap_or_default()
            } else {
                self.selected - old_len + self.titles.len()
            };
            self.scroll
                .scroll_to_item(self.selected, ScrollStrategy::Center);
        }
    }

    pub(super) fn selected_pane(&self) -> Option<&Pane> {
        self.titles.get(self.selected).map(|&i| &self.panes[i])
    }

    pub(super) fn pane_row(
        &self,
        index: usize,
        tabs: &Tabs,
        cx: &Context<Tabs>,
    ) -> gpui::Stateful<Div> {
        let pane = &self.panes[self.titles[index]];
        let key = pane.key;
        let ui = crate::theme::Theme::get(cx).ui();
        let detail = [
            pane.detail.as_str(),
            pane.source
                .map_or("", |i| self.sources[i].metadata.as_str()),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        self.row(index, cx)
            .aria_label(pane.title.clone())
            .aria_description(detail.clone())
            .child(
                div()
                    .text_color(rgb(ui.muted))
                    .child((pane.tab + 1).to_string()),
            )
            .when(
                tabs.groups
                    .get(pane.tab)
                    .is_some_and(|g| g.tree.contains(key)),
                |row| {
                    row.child(
                        tabs.view_header(key, cx)
                            .pane_mark()
                            .text_color(rgb(ui.link)),
                    )
                },
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(pane.title.clone()),
            )
            .child(
                div()
                    .max_w(px(310.))
                    .truncate()
                    .text_color(rgb(ui.muted))
                    .child(detail),
            )
            .when(
                tabs.groups
                    .get(tabs.group)
                    .is_some_and(|g| g.selected == key),
                |row| row.child(div().text_color(rgb(ui.link)).child(tr("Current"))),
            )
            .on_click(cx.listener(move |tabs, _, w, cx| tabs.open_pane_hit(key, w, cx)))
    }
}
