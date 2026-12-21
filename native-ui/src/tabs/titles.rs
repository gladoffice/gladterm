//! A name belongs to an entire split tree. A tab search only changes focus
//! within this window, never attaching or claiming another session.
use super::{
    Client, Group, Panel, Tabs,
    docks::Item,
    find::Scope,
    layout::{Axis, Tile},
    toolbar::cursor_marker,
};
use crate::{
    chat_view::{Draft, TextEdit},
    i18n::tr,
    theme::{Color, Theme, ui_text},
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, MouseButton, Role,
    ScrollHandle, Subscription, Window, div, prelude::*, px, rgb,
};

use gladterm_control::Action as Cmd;

pub(super) const SEARCH: [(Cmd, &str); 5] = [
    (Cmd::Search, "Tab search"),
    (Cmd::Find, "Terminal search"),
    (Cmd::ProjectSearch, "Project search"),
    (Cmd::Palette, "Commands"),
    (Cmd::Help, "Help"),
];

pub(super) struct Titles {
    pub(super) input: Entity<Draft>,
    _subscription: Subscription,
    pub rename: Option<usize>,
    labels: Vec<String>,
    matches: Vec<usize>,
    selected: usize,
    scroll: ScrollHandle,
}

impl Titles {
    fn filter(&mut self, cx: &App) {
        let query = self.input.read(cx).text().trim().to_lowercase();
        self.matches = self
            .labels
            .iter()
            .enumerate()
            .filter_map(|(i, label)| label.contains(&query).then_some(i))
            .collect();
        self.selected = 0;
        if !self.matches.is_empty() {
            self.scroll.scroll_to_item(0);
        }
    }

    fn valid(&self, cx: &App) -> bool {
        let name = self.input.read(cx).text().trim();
        name.is_empty() || crate::worker::caption(name, 80)
    }
}

pub(super) enum Header<'a> {
    Terminal(&'a Client),
    Tool(&'a Item, &'a App),
}

impl Header<'_> {
    fn base_title(&self) -> String {
        match self {
            Self::Tool(item, cx) => item.caption(cx),
            Self::Terminal(page) => {
                let name = page
                    .chat
                    .as_ref()
                    .map_or("PTY", |chat| chat.harness.title.as_str());
                format!("{name} {}", page.view.id)
            }
        }
    }

    fn with_host(&self, title: String) -> String {
        if let Self::Terminal(page) = self
            && let Some(host) = page.route.host()
        {
            return format!("{title} · {}", host.target);
        }
        title
    }

    pub(super) fn default_title(&self) -> String {
        self.with_host(self.base_title())
    }

    pub(super) fn tab_title(&self, group: &Group) -> String {
        self.with_host(group.name.clone().unwrap_or_else(|| self.base_title()))
    }

    pub(super) fn pane_mark(&self) -> Div {
        let mark = div().flex_none();
        match self {
            Self::Tool(item, _) => mark.child(item.icon(18.)),
            Self::Terminal(page) => match &page.chat {
                Some(chat) => mark.child(chat.harness.mark(19.)),
                None => mark.child(crate::icon!("terminal", 18.)),
            },
        }
    }

    pub(super) fn tab_mark(&self, group: &Group) -> Div {
        if let Self::Terminal(page) = self
            && page.chat.is_none()
            && let Tile::Split { axis, .. } = group.tree
        {
            return div().flex_none().child(match axis {
                Axis::Across => crate::icon!("columns-2", 18.),
                Axis::Down => crate::icon!("rows-2", 18.),
            });
        }
        self.pane_mark()
    }
}

impl Tabs {
    pub(super) fn view_header<'a>(&'a self, key: u64, cx: &'a App) -> Header<'a> {
        match self.tools.get(&key) {
            Some(item) => Header::Tool(item, cx),
            None => Header::Terminal(self.pages[self.index(key)].1.read(cx)),
        }
    }

    fn search_input(&self) -> Option<(Cmd, &Entity<Draft>)> {
        match self.panel.as_ref()? {
            Panel::Titles(t) if t.rename.is_none() => Some((Cmd::Search, &t.input)),
            Panel::Find(f) if !f.chat => Some((Cmd::Find, &f.input)),
            Panel::Project(p) => Some((Cmd::ProjectSearch, &p.input)),
            Panel::Commands(p) => Some((p.mode, &p.input)),
            _ => None,
        }
    }

    pub(super) fn open_search(
        &mut self,
        mode: Cmd,
        scope: Scope,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut query = None;
        if let Some((current, input)) = self.search_input() {
            if current == mode || input.read(cx).composing() {
                return;
            }
            if matches!(
                (current, mode),
                (Cmd::Search, Cmd::Find) | (Cmd::Find, Cmd::Search)
            ) {
                query = Some(input.read(cx).text().to_owned());
            }
        }
        match mode {
            Cmd::ProjectSearch => self.open_project(None, w, cx),
            Cmd::Search => self.open_titles(None, w, cx),
            Cmd::Find => self.open_find(false, None, scope, w, cx),
            Cmd::Palette | Cmd::Help => self.open_palette(mode, w, cx),
            _ => unreachable!(),
        }
        if let Some(query) = query
            && let Some((_, input)) = self.search_input()
        {
            input.update(cx, |draft, cx| {
                draft.set_text(query, cx);
                draft.edit(TextEdit::SelectAll, w, cx);
            });
        }
    }

    pub(super) fn search_tab_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((current, input)) = self.search_input() else {
            return false;
        };
        if !w.is_window_active() || event.prefer_character_input || input.read(cx).composing() {
            return false;
        }
        let k = &event.keystroke;
        let (mode, scope) = if k.key == "2"
            && k.modifiers == Modifiers::alt()
            && current == Cmd::Search
            && !self.pages.is_empty()
        {
            (Cmd::Find, Scope::All)
        } else if k.key == "tab" && k.modifiers == Modifiers::control() {
            let mut tabs = SEARCH
                .into_iter()
                .map(|(mode, _)| mode)
                .filter(|m| *m != Cmd::Find || !self.pages.is_empty())
                .cycle();
            tabs.find(|m| *m == current);
            (tabs.next().unwrap(), Scope::Current)
        } else if k.key == "tab"
            && k.modifiers == Modifiers::default()
            && !self.pages.is_empty()
            && matches!(current, Cmd::Search | Cmd::Find)
        {
            (
                if current == Cmd::Search {
                    Cmd::Find
                } else {
                    Cmd::Search
                },
                Scope::Current,
            )
        } else {
            return false;
        };
        if !event.is_held {
            self.open_search(mode, scope, w, cx);
        }
        cx.stop_propagation();
        true
    }

    pub(super) fn search_header(&self, current: Cmd, count: String, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let tabs = SEARCH.map(|(mode, label)| {
            let active = current == mode;
            let enabled = mode != Cmd::Find || !self.pages.is_empty();
            div()
                .id(label)
                .role(Role::Tab)
                .aria_label(tr(label))
                .aria_selected(active)
                .min_w_0()
                .px_2()
                .py_1()
                .rounded_md()
                .text_size(ui_text(cx))
                .text_color(rgb(ui.muted))
                .tooltip(super::tip(format!(
                    "{}    {}",
                    tr(label),
                    self.keys.label(mode)
                )))
                .when(active, |s| {
                    s.bg(rgb(ui.selected))
                        .text_color(rgb(ui.link))
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!enabled, |s| s.opacity(0.45))
                .when(!active && enabled, |s| {
                    s.cursor_pointer()
                        .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |t, _, w, cx| {
                            t.open_search(mode, Scope::Current, w, cx)
                        }))
                })
                .child(div().truncate().child(tr(label)))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                div()
                    .id("search-sections")
                    .role(Role::TabList)
                    .aria_label(tr("Search"))
                    .min_w_0()
                    .flex()
                    .gap_1()
                    .children(tabs),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_size(ui_text(cx))
                    .text_color(rgb(ui.muted))
                    .child(count),
            )
            .child(Self::panel_close(cx))
    }

    pub(super) fn tab_title(&self, index: usize, cx: &App) -> String {
        let group = &self.groups[index];
        self.view_header(group.selected, cx).tab_title(group)
    }

    pub(super) fn open_titles(
        &mut self,
        rename: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            let placeholder = rename.map_or_else(
                || tr("Filter by name or session number").into(),
                |i| self.view_header(self.groups[i].selected, cx).base_title(),
            );
            let mut field = Draft::field(tr("Tab"), placeholder, cx);
            if let Some(i) = rename
                && let Some(name) = &self.groups[i].name
            {
                field.set_text(name.clone(), cx);
                field.edit(TextEdit::SelectAll, w, cx);
            }
            field
        });
        let focus = input.read(cx).focus.clone();
        let subscription = cx.observe(&input, |tabs, _, cx| {
            if let Some(Panel::Titles(panel)) = &mut tabs.panel {
                if panel.rename.is_none() {
                    panel.filter(cx);
                }
                cx.notify();
            }
        });
        let mut panel = Titles {
            input,
            _subscription: subscription,
            rename,
            labels: vec![],
            matches: vec![],
            selected: 0,
            scroll: ScrollHandle::new(),
        };
        if rename.is_none() {
            panel.labels = self
                .groups
                .iter()
                .map(|group| {
                    let label = self.view_header(group.selected, cx);
                    let mut name = label.tab_title(group);
                    if group.name.is_some() {
                        name.push(' ');
                        name.push_str(&label.base_title());
                    }
                    name.to_lowercase()
                })
                .collect();
            panel.filter(cx);
        }
        self.present(Panel::Titles(panel), w, cx);
        w.focus(&focus, cx);
    }

    fn save_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Titles(panel)) = &self.panel else {
            return;
        };
        let Some(i) = panel.rename else { return };
        if panel.input.read(cx).composing() || !panel.valid(cx) {
            return;
        }
        let text = panel.input.read(cx).text().trim();
        self.groups[i].name = (!text.is_empty()).then(|| text.to_owned());
        self.show(w, cx);
    }

    fn jump_to_tab(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Panel::Titles(panel)) = &self.panel
            && !panel.input.read(cx).composing()
        {
            self.panel = None;
            self.select_view(self.groups[i].selected, w, cx);
        }
    }

    pub(super) fn title_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Titles(panel)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || panel.input.read(cx).composing() || event.prefer_character_input
        {
            return;
        }
        let key = &event.keystroke;
        if key.key == "enter" {
            cx.stop_propagation();
            if event.is_held || key.modifiers != Modifiers::default() {
                return;
            }
            if panel.rename.is_some() {
                self.save_name(w, cx);
            } else if let Some(&i) = panel.matches.get(panel.selected) {
                self.jump_to_tab(i, w, cx);
            }
            return;
        }
        if key.modifiers != Modifiers::default() {
            return;
        }
        match key.key.as_str() {
            "escape" => self.show(w, cx),
            "up" | "down" if !panel.matches.is_empty() => {
                let n = panel.matches.len();
                panel.selected = (panel.selected + if key.key == "down" { 1 } else { n - 1 }) % n;
                panel.scroll.scroll_to_item(panel.selected);
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn render_titles(&self, panel: &Titles, card: Div, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        let header = div().flex().gap_3().items_center();
        let title = div()
            .flex_1()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(ui_text(cx));
        let hint = || div().text_size(ui_text(cx)).text_color(rgb(ui.muted));
        if let Some(i) = panel.rename {
            let button = |label| {
                super::picker::button(ui, label)
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            };
            let valid = panel.valid(cx);
            return card
                .child(
                    header
                        .child(title.child(tr("Rename tab")))
                        .child(
                            hint()
                                .child(self.view_header(self.groups[i].selected, cx).base_title()),
                        )
                        .child(Self::panel_close(cx)),
                )
                .child(panel.input.clone())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            hint()
                                .flex_1()
                                .when(!valid, |s| s.text_color(rgb(ui.warning)))
                                .child(tr(if valid {
                                    "Leave blank to restore the default name."
                                } else {
                                    "Use one line of up to 80 characters."
                                })),
                        )
                        .child(
                            button("Cancel")
                                .on_click(cx.listener(|tabs, _, w, cx| tabs.show(w, cx))),
                        )
                        .child(
                            button("Save")
                                .when(!valid, |s| s.opacity(0.5).cursor_default())
                                .when(valid, |s| {
                                    s.bg(rgb(ui.accent))
                                        .text_color(rgb(ui.on_accent))
                                        .hover(|s| s.bg(rgb(ui.accent_hover)))
                                        .on_click(
                                            cx.listener(|tabs, _, w, cx| tabs.save_name(w, cx)),
                                        )
                                }),
                        ),
                );
        }

        let mut rows = div()
            .id("tab-results")
            .role(Role::ListBox)
            .aria_label(tr("Tabs"))
            .track_scroll(&panel.scroll)
            .overflow_y_scroll()
            .min_h_0()
            .flex_1();
        for (row, &i) in panel.matches.iter().enumerate() {
            let group = &self.groups[i];
            let label = self.view_header(group.selected, cx);
            rows = rows.child(
                div()
                    .id(("tab-result", i))
                    .role(Role::ListBoxOption)
                    .aria_label(label.tab_title(group))
                    .aria_selected(row == panel.selected)
                    .h(px(41.))
                    .flex()
                    .items_center()
                    .px_3()
                    .gap_3()
                    .rounded_md()
                    .cursor_pointer()
                    .when(row == panel.selected, |s| {
                        s.relative()
                            .bg(rgb(ui.selected))
                            .child(cursor_marker(Color(ui.link)))
                    })
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, w, cx| tabs.jump_to_tab(i, w, cx)))
                    .child(hint().w(px(23.)).child((i + 1).to_string()))
                    .child(label.tab_mark(group).w(px(20.)).text_color(rgb(ui.link)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(label.tab_title(group)),
                    )
                    .when(matches!(group.tree, Tile::Split { .. }), |s| {
                        s.child(hint().child(tr("Split")))
                    })
                    .when(group.name.is_some(), |s| {
                        s.child(hint().child(label.base_title()))
                    })
                    .when(i == self.group, |s| {
                        s.child(
                            hint()
                                .rounded_md()
                                .px_2()
                                .py(px(2.))
                                .bg(rgb(ui.accent))
                                .text_color(rgb(ui.on_accent))
                                .child(tr("Current")),
                        )
                    }),
            );
        }
        card.max_w(px(840.))
            .h_full()
            .child(self.search_header(
                Cmd::Search,
                format!("{} / {}", panel.matches.len(), self.groups.len()),
                cx,
            ))
            .child(panel.input.clone())
            .when(panel.matches.is_empty(), |s| {
                s.child(tr("No matching tabs. Try a shorter name."))
            })
            .child(rows)
            .children(crate::scrollbar::vertical(&panel.scroll, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        cx.global::<crate::theme::Preferences>()
                            .status_bar(div())
                            .text_color(rgb(ui.muted))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(tr("Up/Down   Select     Enter   Switch     Esc   Back")),
                    )
                    .when(!self.pages.is_empty(), |row| {
                        row.child(
                            super::picker::button(ui, "Search all terminals")
                                .flex()
                                .gap_2()
                                .items_center()
                                .text_color(rgb(ui.link))
                                .text_size(crate::theme::ui_text(cx))
                                .child(hint().child("Alt+2"))
                                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                                .on_click(cx.listener(|tabs, _, w, cx| {
                                    tabs.open_search(Cmd::Find, Scope::All, w, cx)
                                })),
                        )
                    }),
            )
    }
}
