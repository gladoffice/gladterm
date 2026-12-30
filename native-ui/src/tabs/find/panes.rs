//! Local titles stay searchable even when a terminal is offline. The daemon
//! can enrich a pane with a session name and program, but never owns its focus.
use super::*;
use crate::tabs::titles::{Header, Mark};

#[derive(PartialEq)]
pub(in crate::tabs) struct Pane {
    pub key: u64,
    pub title: String,
    tab: usize,
    detail: String,
    mark: Mark,
    current: bool,
    source: Option<Id>,
}

impl Tabs {
    /// One source per session. Two SSH aliases can show the same one.
    pub(in crate::tabs) fn find_sources(&self, cx: &App) -> (Vec<Source>, Vec<Pane>) {
        let current = self
            .active_page()
            .map(|p| p.0)
            .or(self.last_terminal)
            .filter(|key| self.pages.iter().any(|(k, _)| k == key))
            .or_else(|| self.pages.first().map(|p| p.0));
        let mut sources: Vec<Source> = Vec::with_capacity(self.pages.len());
        let mut panes = Vec::new();
        for (tab, group) in self.groups.iter().enumerate() {
            let start = panes.len();
            group.tree.for_each_pane(&mut |key| {
                let header = self.view_header(key, cx);
                let source = if let Header::Terminal(page) = &header {
                    let current = Some(key) == current;
                    let source = Source::new(key, page, current, group.name.as_deref());
                    let id = source.id.clone();
                    match sources.iter_mut().find(|s| s.id == id) {
                        Some(known) if current => *known = source,
                        Some(_) => {}
                        None => sources.push(source),
                    }
                    Some(id)
                } else {
                    None
                };
                panes.push(Pane {
                    key,
                    tab,
                    source,
                    title: header.tab_title(group),
                    mark: header.mark(),
                    current: tab == self.group && key == group.selected,
                    detail: if group.name.is_some() {
                        header.base_title()
                    } else {
                        String::new()
                    },
                });
                // A group-name match restores the selected split first, while
                // the session list keeps its original left-to-right order.
                if key == group.selected {
                    panes[start..].rotate_right(1);
                }
            });
        }
        (sources, panes)
    }
}

impl Find {
    fn matching_panes(&self) -> Vec<u64> {
        // Panes without a terminal belong to the window, not to a session.
        let all = self.all_checked();
        // Without a query, list the panes to choose from. One is no choice.
        if self.query.is_empty() && !(all && self.panes.len() > 1) {
            return Vec::new();
        }
        let Some(pattern) = &self.pattern else {
            return Vec::new();
        };
        let matches = |s: &str| !s.is_empty() && pattern.is_match(s);
        let mut found: Vec<_> = self
            .panes
            .iter()
            .filter(|pane| {
                let source = self.pane_source(pane);
                source.map_or(all, |s| s.checked)
                    && (matches(&pane.title)
                        || matches(&pane.detail)
                        || source.is_some_and(|s| matches(&s.metadata)))
            })
            .collect();
        // Searching for PTY 2 should not jump to PTY 12 on an earlier tab.
        if !self.options.regex
            && let Ok(id) = self.query.parse::<u64>()
        {
            found.sort_by_key(|p| p.source.as_ref().is_none_or(|s| s.1 != id));
        }
        found.into_iter().map(|p| p.key).collect()
    }

    pub(super) fn pane_hits(&mut self) {
        let old_len = self.titles.len();
        let selected = self.titles.get(self.selected).copied();
        self.titles = self.matching_panes();
        // A late list reply must not steal an output match the user chose.
        if self.navigated {
            let at = if let Some(key) = selected {
                self.titles
                    .iter()
                    .position(|&k| k == key)
                    .unwrap_or_default()
            } else {
                self.selected - old_len + self.titles.len()
            };
            // A title can change many times a second. Leave the list alone
            // unless the chosen row moved.
            if at != self.selected {
                self.selected = at;
                self.scroll.scroll_to_item(at, ScrollStrategy::Center);
            }
            // The only row can go away with its pane.
            self.navigated = self.len() > 0;
        }
    }

    fn pane_source(&self, pane: &Pane) -> Option<&Source> {
        self.source(pane.source.as_ref()?)
    }

    fn pane(&self, index: usize) -> Option<&Pane> {
        let key = self.titles.get(index)?;
        self.panes.iter().find(|p| p.key == *key)
    }

    pub(super) fn selected_pane(&self) -> Option<&Pane> {
        self.pane(self.selected)
    }

    pub(super) fn pane_row(&self, index: usize, cx: &Context<SearchWindow>) -> gpui::Stateful<Div> {
        let Some(pane) = self.pane(index) else {
            return self.row(index, ("match", index), cx);
        };
        let ui = crate::theme::Theme::get(cx).ui();
        let detail = [
            pane.detail.as_str(),
            self.pane_source(pane).map_or("", |s| s.metadata.as_str()),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let key = pane.key;
        self.row(index, gpui::ElementId::NamedInteger("pane".into(), key), cx)
            .aria_label(pane.title.clone())
            .said_when(self.navigated && index == self.selected, pane.title.clone())
            .aria_description(if pane.current {
                format!("{detail} · {}", tr("Current"))
            } else {
                detail.clone()
            })
            .child(
                div()
                    .text_color(rgb(ui.muted))
                    .child((pane.tab + 1).to_string()),
            )
            .child(pane.mark.icon().text_color(rgb(ui.link)))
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
            .when(pane.current, |row| {
                row.child(div().text_color(rgb(ui.link)).child(tr("Current")))
            })
            .on_click(cx.listener(move |search, _, _, cx| {
                if let Section::Find(f) = &mut search.section {
                    let Some(at) = f.titles.iter().position(|k| *k == key) else {
                        return;
                    };
                    f.selected = at;
                    f.occurrence = 0;
                    f.navigated = true;
                }
                search.jump(cx);
            }))
    }
}
