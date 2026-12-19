//! Search and marks refer to stable indexes in one picker snapshot. A filtered
//! batch never reaches hidden rows, even when all marked rows are hidden.
use super::{Batch, Panel, Route, Sessions, Tabs, wire};
use crate::{
    chat_view::{Draft, TextEdit},
    i18n::{msg, tr},
    tabs::tip,
    theme::Theme,
};
use gpui::{
    App, Context, Div, Entity, KeyDownEvent, Modifiers, Role, ScrollHandle, Stateful, Subscription,
    Window, div, prelude::*, px, rgb,
};
use std::collections::HashSet;

mod filter;

pub(super) fn session_title(id: u64) -> String {
    msg("Session {}", &[&format!("(PTY) {id}")])
}

use filter::{Field, Filters};

const FIELDS: [(Field, &str); 5] = [
    (Field::Kind, "T"),
    (Field::Status, "S"),
    (Field::Directory, "D"),
    (Field::Sort, "O"),
    (Field::Group, "G"),
];

struct Menu {
    field: Field,
    cursor: usize,
    scroll: ScrollHandle,
}

pub(in crate::tabs) struct Picker {
    pub(super) search: Entity<Draft>,
    query: String,
    _subscription: Subscription,
    filters: Filters,
    menu: Option<Menu>,
    folded: HashSet<String>,
    items: Vec<Item>,
    pub rows: Vec<usize>,
    pub cursor: usize,
    // Only an explicit uncheck returns to all visible rows. A refresh can
    // remove the last marked session, leaving an empty selection.
    pub(super) marked: Option<HashSet<usize>>,
    pub scroll: ScrollHandle,
    pub(super) rename: Option<Rename>,
}

pub(super) struct Rename {
    index: usize,
    pub(super) name: Entity<Draft>,
    _subscription: Subscription,
    error: Option<String>,
}

fn field(placeholder: String, cx: &mut Context<Tabs>) -> Entity<Draft> {
    cx.new(|cx| Draft::pane_field(placeholder, cx))
}

// Scrolling counts project headings, but selection and batch actions only see rows.
enum Item {
    Heading { title: String, count: usize },
    Row(usize),
}

impl Picker {
    pub(super) fn new(list: &wire::SessionList, selected: usize, cx: &mut Context<Tabs>) -> Self {
        let search = field(tr("Name, project, program or ID    Ctrl+F").into(), cx);
        let subscription = cx.observe(&search, |tabs, field, cx| {
            let query = field.read(cx).text().trim().to_lowercase();
            if let Some(Sessions { list, picker, .. }) = &mut tabs.sessions
                && !picker.composing(cx)
                && picker.query != query
            {
                picker.query = query;
                picker.filter_rows(list);
                cx.notify();
            }
        });
        let scroll = ScrollHandle::new();
        let mut picker = Self {
            search,
            query: String::new(),
            _subscription: subscription,
            filters: Filters::default(),
            menu: None,
            folded: HashSet::new(),
            rows: Vec::new(),
            items: Vec::new(),
            cursor: selected,
            marked: None,
            scroll,
            rename: None,
        };
        picker.filter_rows(list);
        picker.select(selected);
        picker
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.rename
            .as_ref()
            .map_or(&self.search, |r| &r.name)
            .read(cx)
            .composing()
    }

    pub(super) fn filtered(&self) -> bool {
        self.filters.filtered() || !self.query.is_empty() || !self.folded.is_empty()
    }

    pub(super) fn end_label(&self) -> &'static str {
        if self.marked.is_some() {
            "End selected"
        } else if self.filtered() {
            "End filtered"
        } else {
            "End all"
        }
    }

    fn filter_rows(&mut self, list: &wire::SessionList) {
        self.folded.clear();
        self.rows.clear();
        self.rebuild(list);
        self.scroll.scroll_to_item(0);
    }

    pub(in crate::tabs) fn rebuild(&mut self, list: &wire::SessionList) {
        let selected = self.rows.get(self.cursor).copied();
        let matches = self.filters.matching(&list.entries, &self.query);
        self.items.clear();
        self.rows.clear();
        let mut start = 0;
        while start < matches.len() {
            let title = self.filters.group(&list.entries[matches[start]]);
            let mut end = start + 1;
            while end < matches.len() && self.filters.group(&list.entries[matches[end]]) == title {
                end += 1;
            }
            if let Some(title) = title {
                let folded = self.folded.contains(&title);
                self.items.push(Item::Heading {
                    title,
                    count: end - start,
                });
                if folded {
                    start = end;
                    continue;
                }
            }
            for &i in &matches[start..end] {
                self.items.push(Item::Row(self.rows.len()));
                self.rows.push(i);
            }
            start = end;
        }
        self.cursor = self
            .rows
            .iter()
            .position(|&i| Some(i) == selected)
            .unwrap_or(0);
    }

    fn select(&mut self, index: usize) {
        if let Some(pos) = self.rows.iter().position(|&i| i == index) {
            self.cursor = pos;
            self.reveal();
        }
    }

    fn reveal(&self) {
        if let Some(index) = self
            .items
            .iter()
            .position(|item| matches!(item, Item::Row(row) if *row == self.cursor))
        {
            self.scroll
                .scroll_to_item(if self.cursor == 0 { 0 } else { index });
        }
    }

    pub(super) fn refresh(&mut self, old: &wire::SessionList, new: &wire::SessionList) {
        let selected = self.rows.get(self.cursor).map(|&i| old.entries[i].id);
        if !self.folded.is_empty() {
            let projects: HashSet<_> = new
                .entries
                .iter()
                .filter_map(|e| self.filters.group(e))
                .collect();
            self.folded.retain(|p| projects.contains(p));
        }
        if let Some(marked) = &mut self.marked {
            let ids: HashSet<_> = marked.drain().map(|i| old.entries[i].id).collect();
            for (i, entry) in new.entries.iter().enumerate() {
                if ids.contains(&entry.id) {
                    marked.insert(i);
                }
            }
        }
        if self
            .menu
            .as_ref()
            .is_some_and(|m| m.field == Field::Directory)
            && self.filters.items(Field::Directory, old)
                != self.filters.items(Field::Directory, new)
        {
            self.menu = None;
        }
        self.rebuild(new);
        self.cursor = self
            .rows
            .iter()
            .position(|&i| Some(new.entries[i].id) == selected)
            .unwrap_or(0);
    }

    fn all_checked(&self) -> bool {
        !self.rows.is_empty()
            && self
                .marked
                .as_ref()
                .is_some_and(|marked| self.rows.iter().all(|i| marked.contains(i)))
    }

    fn toggle(&mut self, index: Option<usize>) {
        let clear_visible = index.is_none() && self.all_checked();
        let marked = self.marked.get_or_insert_default();
        if let Some(i) = index {
            if !marked.insert(i) {
                marked.remove(&i);
            }
        } else if clear_visible {
            for i in &self.rows {
                marked.remove(i);
            }
        } else {
            marked.extend(&self.rows);
        }
        if marked.is_empty() {
            self.marked = None;
        }
    }

    pub(super) fn controls(&self, list: &wire::SessionList, cx: &Context<Tabs>) -> Div {
        let ui = Theme::get(cx).ui();
        let chip = |id: &'static str, label: &'static str, active: bool| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(tr(label))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .cursor_pointer()
                .rounded_md()
                .bg(rgb(if active { ui.selected } else { ui.control }))
                .text_color(rgb(if active { ui.link } else { ui.text }))
                .hover(|s| s.bg(rgb(ui.hover)))
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_1()
            .text_size(crate::theme::pane_text(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        chip(
                            "select-visible",
                            "Select visible sessions    Ctrl+A",
                            self.marked.is_some(),
                        )
                        .role(Role::CheckBox)
                        .aria_toggled(self.all_checked().into())
                        .child(crate::icons::checkbox(self.all_checked(), ui))
                        .tooltip(tip(tr("Select visible sessions    Ctrl+A")))
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.toggle_sessions(None, w, cx))),
                    )
                    .child(
                        div()
                            .id("session-search")
                            .min_w_0()
                            .flex_1()
                            .aria_label(tr("Filter sessions"))
                            .child(self.search.clone()),
                    )
                    .when(!self.search.read(cx).text().is_empty(), |row| {
                        row.child(
                            chip("clear-session-search", "Clear", false)
                                .child(crate::icon!("x", 15.))
                                .tooltip(tip(tr("Clear")))
                                .on_click(cx.listener(|tabs, _, w, cx| {
                                    if let Some(Sessions { picker, .. }) = &tabs.sessions
                                        && !picker.composing(cx)
                                    {
                                        picker.search.update(cx, |field, cx| {
                                            field.set_text(String::new(), cx)
                                        });
                                        w.focus(&tabs.session_focus, cx);
                                    }
                                })),
                        )
                    }),
            )
            .child({
                let mut bar = div().flex().flex_wrap().gap_1();
                for (field, key) in FIELDS {
                    let mut label = self.filters.label(field);
                    if field == Field::Sort {
                        label = msg("Sort by {}", &[&label]);
                    }
                    let expanded = self.menu.as_ref().is_some_and(|m| m.field == field);
                    let active = self.filters.active(field) || expanded;
                    bar = bar.child(
                        div()
                            .id(("session-chip", field as usize))
                            .role(Role::Button)
                            .aria_label(label.clone())
                            .aria_expanded(expanded)
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .py_1()
                            .cursor_pointer()
                            .max_w(px(155.))
                            .rounded_md()
                            .bg(rgb(if active { ui.selected } else { ui.control }))
                            .text_color(rgb(if active { ui.link } else { ui.text }))
                            .hover(|s| s.bg(rgb(ui.hover)))
                            .tooltip(tip(format!("{label}    {key}")))
                            .child(div().min_w_0().truncate().child(label))
                            .child(if expanded {
                                crate::icon!("chevron-up", 13.)
                            } else {
                                crate::icon!("chevron-down", 13.)
                            })
                            .on_click(
                                cx.listener(move |tabs, _, w, cx| tabs.toggle_menu(field, w, cx)),
                            ),
                    );
                    if field == Field::Sort {
                        bar = bar.child(
                            chip("reverse-order", "Reverse sort order    I", false)
                                .child(if self.filters.reversed() {
                                    crate::icon!("arrow-down", 15.)
                                } else {
                                    crate::icon!("arrow-up", 15.)
                                })
                                .tooltip(tip(tr("Reverse sort order    I")))
                                .on_click(
                                    cx.listener(|tabs, _, w, cx| tabs.reverse_sessions(w, cx)),
                                ),
                        );
                    }
                }
                bar
            })
            .when_some(self.menu.as_ref(), |d, menu| {
                let mut options = div()
                    .id("session-options")
                    .role(Role::ListBox)
                    .aria_label(self.filters.label(menu.field))
                    .max_h(px(144.))
                    .overflow_y_scroll()
                    .track_scroll(&menu.scroll)
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(ui.border))
                    .bg(rgb(ui.popup))
                    .on_mouse_down_out(cx.listener(|tabs, _, _, cx| {
                        if let Some(s) = &mut tabs.sessions {
                            s.picker.menu = None;
                            cx.notify();
                        }
                    }));
                for (i, (label, checked)) in
                    self.filters.items(menu.field, list).into_iter().enumerate()
                {
                    let field = menu.field;
                    options = options.child(
                        div()
                            .id(("session-option", i))
                            .role(Role::ListBoxOption)
                            .aria_label(label.clone())
                            .aria_selected(checked)
                            .when(i == menu.cursor, |d| d.aria_active_descendant())
                            .flex()
                            .items_center()
                            .h(px(26.))
                            .px_2()
                            .gap_1()
                            .cursor_pointer()
                            .when(i == menu.cursor, |d| d.bg(rgb(ui.selected)))
                            .hover(|d| d.bg(rgb(ui.hover)))
                            .tooltip(tip(label.clone()))
                            .child(div().size(px(15.)).flex_none().when(checked, |d| {
                                d.child(crate::icon!("check", 15.).text_color(rgb(ui.link)))
                            }))
                            .child(div().truncate().child(label))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                tabs.choose_filter(field, i, false, w, cx)
                            })),
                    );
                }
                d.child(options.children(crate::scrollbar::vertical(&menu.scroll, cx)))
            })
    }
}

impl Tabs {
    pub(super) fn access_target<'a>(
        &self,
        route: &Route,
        list: &wire::SessionList,
        cx: &'a App,
    ) -> Option<&'a crate::Client> {
        self.active_page().map(|(_, c)| c.read(cx)).filter(|p| {
            p.route == *route
                && !matches!(p.mode, crate::Mode::Disconnected)
                && list.index_of(p.view.id).is_some()
        })
    }

    fn toggle_menu(&mut self, field: Field, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Sessions { picker, .. }) = &mut self.sessions
            && !picker.composing(cx)
        {
            picker.menu = if picker.menu.as_ref().is_some_and(|m| m.field == field) {
                None
            } else {
                Some(Menu {
                    field,
                    cursor: 0,
                    scroll: ScrollHandle::new(),
                })
            };
            w.focus(&self.session_focus, cx);
            cx.notify();
        }
    }

    fn choose_filter(
        &mut self,
        field: Field,
        index: usize,
        close: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Sessions { picker, list, .. }) = &mut self.sessions
            && let Some(menu) = &mut picker.menu
        {
            picker.filters.choose(field, index, &list.entries);
            menu.cursor = index;
            if close || matches!(field, Field::Group | Field::Sort) {
                picker.menu = None;
            }
            if field == Field::Sort {
                picker.rebuild(list);
                picker.reveal();
            } else {
                picker.filter_rows(list);
            }
            w.focus(&self.session_focus, cx);
            cx.notify();
        }
    }

    fn reverse_sessions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Sessions { picker, list, .. }) = &mut self.sessions
            && !picker.composing(cx)
        {
            picker.filters.reverse();
            picker.rebuild(list);
            picker.reveal();
            w.focus(&self.session_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_sessions(
        &mut self,
        index: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Sessions { picker, .. }) = &mut self.sessions
            && !picker.composing(cx)
        {
            picker.toggle(index);
            if let Some(i) = index
                && let Some(row) = picker.rows.iter().position(|&n| n == i)
            {
                picker.cursor = row;
            }
            w.focus(&self.session_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn session_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        use gladterm_control::Action as Cmd;
        let Some(Sessions { picker, list, .. }) = &mut self.sessions else {
            return;
        };
        if !w.is_window_active() || e.prefer_character_input || picker.composing(cx) {
            return;
        }
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let plain = mods == Modifiers::default();
        if picker.rename.is_some() {
            if plain && matches!(key, "escape" | "enter") {
                cx.stop_propagation();
                if !e.is_held {
                    if key == "escape" {
                        self.cancel_rename(w, cx)
                    } else {
                        self.save_session_name(w, cx)
                    }
                }
            }
            return;
        }
        if let Some(menu) = &mut picker.menu {
            cx.stop_propagation();
            let field = menu.field;
            let index = menu.cursor;
            match key {
                "up" | "down" => {
                    let count = picker.filters.items(field, list).len();
                    menu.cursor = (index + if key == "up" { count - 1 } else { 1 }) % count;
                    menu.scroll.scroll_to_item(menu.cursor);
                    cx.notify();
                }
                "enter" | "space" if plain && !e.is_held => {
                    self.choose_filter(field, index, key == "enter", w, cx)
                }
                "escape" | "tab" => self.toggle_menu(field, w, cx),
                _ => {}
            }
            return;
        }
        let focused = picker.search.read(cx).focus.is_focused(w);
        let current = picker.rows.get(picker.cursor).copied();
        if !list.entries.is_empty() && mods == Modifiers::secondary_key(cx) && key == "f" {
            w.focus(&picker.search.read(cx).focus.clone(), cx);
            picker
                .search
                .update(cx, |s, cx| s.edit(TextEdit::SelectAll, w, cx));
        } else if key == "tab" && (plain || mods == Modifiers::shift()) {
            picker.filters.cycle_status(!plain);
            picker.filter_rows(list);
            w.focus(&self.session_focus, cx);
            cx.notify();
        } else if mods == Modifiers::alt() && !e.is_held && matches!(key, "a" | "delete") {
            self.request_batch(
                if key == "a" {
                    Batch::Attach
                } else {
                    Batch::EndAll
                },
                w,
                cx,
            );
        } else if focused && plain && key == "escape" {
            w.focus(&self.session_focus, cx);
        } else if focused && !(plain && matches!(key, "up" | "down" | "enter" | "f2" | "f5")) {
            return;
        } else if !focused && mods == Modifiers::secondary_key(cx) && key == "a" {
            self.toggle_sessions(None, w, cx);
        } else if plain
            && !e.is_held
            && let Some((field, _)) = FIELDS
                .into_iter()
                .find(|(_, k)| k.eq_ignore_ascii_case(key))
        {
            self.toggle_menu(field, w, cx);
        } else if plain && !e.is_held && key == "i" {
            self.reverse_sessions(w, cx);
        } else if plain
            && let Some(i) = current
            && matches!(
                key,
                "up" | "down" | "home" | "end" | "delete" | "enter" | "w" | "space" | "f2"
            )
        {
            match key {
                "up" | "down" | "home" | "end" => {
                    let last = picker.rows.len() - 1;
                    picker.cursor = match key {
                        "up" => picker.cursor.saturating_sub(1),
                        "down" => (picker.cursor + 1).min(last),
                        "home" => 0,
                        _ => last,
                    };
                    picker.reveal();
                    cx.notify();
                }
                _ if e.is_held => {}
                "space" => self.toggle_sessions(Some(i), w, cx),
                "f2" => self.rename_session(i, w, cx),
                "delete" => self.confirm_end(i, w, cx),
                _ => self.choose(i, key == "w", w, cx),
            }
        } else {
            match self.keys.lookup(&e.keystroke).filter(|_| !e.is_held) {
                Some(Cmd::Inbox) => self.toggle_inbox(w, cx),
                Some(cmd @ (Cmd::Settings | Cmd::Hosts | Cmd::Plugins | Cmd::Keys)) => {
                    self.open_settings(cmd, w, cx)
                }
                Some(Cmd::Palette) => self.open_palette(Cmd::Palette, w, cx),
                Some(Cmd::NewTab) => self.open_session(None, w, cx),
                Some(Cmd::Sessions) => self.close_sessions(w, cx),
                _ if plain => match key {
                    "a" if !e.is_held
                        && self
                            .sessions
                            .as_ref()
                            .and_then(|s| self.access_target(&s.route, &s.list, cx))
                            .is_some() =>
                    {
                        self.change_access(w, cx)
                    }
                    "f5" => self.update_sessions(true, cx),
                    "escape" => self.close_sessions(w, cx),
                    _ => {}
                },
                _ => {}
            }
        }
        cx.stop_propagation();
    }
}

impl Tabs {
    pub(super) fn session_rows(
        &self,
        route: &Route,
        list: &wire::SessionList,
        picker: &Picker,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let mut rows = div()
            .id("session-list")
            .role(Role::List)
            .aria_label(tr("Sessions"))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&picker.scroll);
        if picker.items.is_empty() {
            return rows.child(div().py_2().text_color(rgb(ui.muted)).child(tr(
                "No matching sessions. Clear the search or change the filter.",
            )));
        }
        for (index, item) in picker.items.iter().enumerate() {
            let row = match item {
                Item::Row(row) => *row,
                Item::Heading { title, count } => {
                    let folded = picker.folded.contains(title);
                    let title = title.clone();
                    rows = rows.child(
                        div()
                            .id(("session-group", index))
                            .role(Role::Button)
                            .aria_label(title.clone())
                            .aria_expanded(!folded)
                            .flex()
                            .items_center()
                            .gap_1()
                            .h(px(32.))
                            .px_1()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(ui.hover)))
                            .text_color(rgb(ui.link))
                            .text_size(crate::theme::pane_text(cx))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .tooltip(tip(title.clone()))
                            .child(if folded {
                                crate::icon!("chevron-right", 14.)
                            } else {
                                crate::icon!("chevron-down", 14.)
                            })
                            .child(div().min_w_0().truncate().child(title.clone()))
                            .child(div().text_color(rgb(ui.muted)).child(count.to_string()))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                if let Some(Sessions { picker, list, .. }) = &mut tabs.sessions {
                                    if !picker.folded.remove(&title) {
                                        picker.folded.insert(title.clone());
                                    }
                                    picker.rebuild(list);
                                    w.focus(&tabs.session_focus, cx);
                                    cx.notify();
                                }
                            })),
                    );
                    continue;
                }
            };
            let i = picker.rows[row];
            let entry = &list.entries[i];
            let tab = self.session_index(route, &list.instance, entry.id, cx);
            let draft = self.kept_draft(&list.instance, entry.id)
                || tab.is_some_and(|t| self.pages[t].1.read(cx).conversation.has_draft(cx));
            let harness = entry
                .agent
                .as_deref()
                .and_then(crate::chat::Harness::lookup);
            let chat = tab.and_then(|i| self.pages[i].1.read(cx).chat.as_ref());
            let program = harness
                .map(|h| h.title())
                .or_else(|| chat.map(|c| c.harness.title.as_str()))
                .or(entry.agent.as_deref())
                .or(entry.program.as_deref());
            let session = session_title(entry.id);
            let title = entry.name.as_deref().unwrap_or(&session);
            let state = if entry.exit.is_some() {
                tr("Finished").to_owned()
            } else {
                format!("PID {}", entry.pid)
            };
            let directory = filter::directory(entry);
            let mut details = vec![];
            if let Some(program) = program {
                details.push(program);
            }
            details.push(&state);
            if let Some(name) = &entry.workspace {
                details.push(name);
            }
            details.push(&directory);
            let details = details.join("  ·  ");
            let (label, subtitle, description) = if let Some(name) = &entry.name {
                (
                    name.clone(),
                    format!("{}  ·  {details}", entry.id),
                    format!("{session}  ·  {details}"),
                )
            } else {
                (entry.id.to_string(), details.clone(), details)
            };
            let action = match tab {
                Some(t) if Some(t) == self.current => "Current",
                Some(_) => "Switch",
                None if entry.controlled => "Watch",
                None if entry.exit.is_some() => "View",
                None => "Attach",
            };
            let checked = picker
                .marked
                .as_ref()
                .is_some_and(|marked| marked.contains(&i));
            let id = entry.id;
            let current = move |tabs: &Tabs| tabs.sessions.as_ref()?.list.index_of(id);
            let cell = div()
                .id(("session-row", id))
                .role(Role::ListItem)
                .aria_label(title.to_owned())
                .aria_description(description.clone())
                .aria_selected(row == picker.cursor)
                .when(row == picker.cursor && picker.menu.is_none(), |s| {
                    s.aria_active_descendant()
                })
                .flex()
                .items_center()
                .h((crate::theme::pane_text(cx) * 2. + px(14.)).max(px(48.)))
                .rounded_md()
                .px_1()
                .gap_1()
                .text_size(crate::theme::pane_text(cx))
                .when(row == picker.cursor, |s| s.bg(rgb(ui.selected)))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(ui.hover)))
                .on_click(cx.listener(move |tabs, _, w, cx| {
                    if let Some(s) = &mut tabs.sessions
                        && let Some(i) = s.list.index_of(id)
                    {
                        s.picker.select(i);
                        tabs.choose(i, false, w, cx)
                    }
                }))
                .child(
                    div()
                        .id(("mark-session", id))
                        .role(Role::CheckBox)
                        .aria_label(tr("Toggle selection    Space"))
                        .aria_description(title.to_owned())
                        .aria_toggled(checked.into())
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(18.))
                        .h_full()
                        .child(crate::icons::checkbox(checked, ui))
                        .tooltip(tip(tr("Toggle selection    Space")))
                        .on_click(cx.listener(move |tabs, _, w, cx| {
                            cx.stop_propagation();
                            if let Some(i) = current(tabs) {
                                tabs.toggle_sessions(Some(i), w, cx);
                            }
                        })),
                )
                .when_some(
                    entry
                        .agent
                        .as_deref()
                        .and_then(|name| crate::icons::agent_mark(name, 18.))
                        .or_else(|| chat.map(|c| c.harness.mark(18.))),
                    |d, mark| d.child(mark),
                )
                .child(
                    div()
                        .id(("session-name", id))
                        .min_w_0()
                        .flex_1()
                        .line_height(crate::theme::pane_text(cx) + px(4.))
                        .tooltip(tip(format!("{title}  ·  {description}")))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .child(label),
                                )
                                .child(self.agent_status(cx, entry.state, ui)),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(crate::theme::pane_text(cx))
                                .text_color(rgb(ui.muted))
                                .child(subtitle),
                        ),
                )
                .when(draft, |s| {
                    s.child(
                        div()
                            .text_size(crate::theme::pane_text(cx))
                            .text_color(rgb(ui.warning))
                            .child(tr("Draft")),
                    )
                })
                .child(
                    div()
                        .text_color(rgb(if tab.is_none() && entry.controlled {
                            ui.warning
                        } else {
                            ui.link
                        }))
                        .child(tr(action)),
                )
                .when(self.can_end(tab, entry, &list.instance, cx), |row| {
                    row.child(
                        div()
                            .id(("session-rename", id))
                            .role(Role::Button)
                            .aria_label(tr("Rename session"))
                            .aria_description(title.to_owned())
                            .rounded_md()
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(23.))
                            .text_color(rgb(ui.muted))
                            .hover(|s| s.text_color(rgb(ui.link)))
                            .tooltip(tip(tr("Rename session    F2")))
                            .child(crate::icon!("pencil", 14.))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                cx.stop_propagation();
                                if let Some(i) = current(tabs) {
                                    tabs.rename_session(i, w, cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .id(("end-session", id))
                            .role(Role::Button)
                            .aria_label(tr(if entry.exit.is_some() {
                                "Remove session"
                            } else {
                                "End session"
                            }))
                            .aria_description(title.to_owned())
                            .rounded_md()
                            .px_1()
                            .py_1()
                            .bg(rgb(0x432733))
                            .hover(|s| s.bg(rgb(0x61313a)))
                            .text_color(rgb(0xffb2b5))
                            .child(tr(if entry.exit.is_some() {
                                "Remove"
                            } else {
                                "End"
                            }))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                cx.stop_propagation();
                                if let Some(i) = current(tabs) {
                                    tabs.confirm_end(i, w, cx);
                                }
                            })),
                    )
                });
            rows = rows.child(cell);
        }
        rows.children(crate::scrollbar::vertical(&picker.scroll, cx))
    }
}

impl Rename {
    fn valid(&self, cx: &App) -> bool {
        let name = self.name.read(cx).text();
        name.trim().len() <= 128 && !name.chars().any(char::is_control)
    }
}

impl Tabs {
    fn rename_session(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.sessions
        else {
            return;
        };
        let entry = &list.entries[index];
        if picker.composing(cx)
            || !self.can_end(
                self.session_index(route, &list.instance, entry.id, cx),
                entry,
                &list.instance,
                cx,
            )
        {
            return;
        }
        let input = field(session_title(entry.id), cx);
        input.update(cx, |field, cx| {
            field.set_text(entry.name.clone().unwrap_or_default(), cx);
            field.edit(TextEdit::SelectAll, w, cx);
        });
        w.focus(&input.read(cx).focus.clone(), cx);
        let subscription = cx.observe(&input, |_, _, cx| cx.notify());
        if let Some(Sessions { picker, .. }) = &mut self.sessions {
            picker.rename = Some(Rename {
                index,
                name: input,
                _subscription: subscription,
                error: None,
            });
        }
        w.set_window_title(tr("GladTerm · Rename session"));
        cx.notify();
    }

    pub(super) fn cancel_rename(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Sessions { picker, .. }) = &mut self.sessions {
            picker.rename = None;
            w.focus(&self.session_focus, cx);
            w.set_window_title(tr("GladTerm · Sessions"));
            cx.notify();
        }
    }

    fn save_session_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.sessions
        else {
            return;
        };
        let Some(rename) = &picker.rename else { return };
        if picker.composing(cx) || !rename.valid(cx) {
            return;
        }
        let name = rename.name.read(cx).text().trim().to_owned();
        let index = rename.index;
        let id = list.entries[index].id;
        let path = route.path().to_owned();
        let instance = list.instance.clone();
        let attached = self
            .session_index(route, &list.instance, id, cx)
            .map(|i| self.pages[i].1.read(cx).view.rename(&name));
        let updated = (!name.is_empty()).then(|| name.clone());
        let job = cx.background_spawn(async move {
            if let Some(done) = attached {
                done?
                    .recv()
                    .await
                    .map_err(|_| "Connection lost. Check the session list.")??;
                Ok::<_, String>(())
            } else {
                wire::Session::rename(&path, &instance, id, &name)
                    .await
                    .map_err(|e| e.to_string())
            }
        });
        let mut panel = self.sessions.take().unwrap();
        self.present(Panel::Busy, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                let Sessions { list, picker, .. } = &mut panel;
                match result {
                    Ok(()) => {
                        list.entries[index].name = updated;
                        picker.rename = None;
                        picker.rebuild(list);
                        picker.select(index);
                    }
                    Err(reason) => {
                        picker.rename.as_mut().unwrap().error = Some(msg(
                            "Cannot rename this session. Press Esc and refresh with F5. {}",
                            &[&tr(&reason)],
                        ));
                    }
                }
                tabs.finish_sessions(panel, w, cx);
            });
        })
        .detach();
    }

    pub(super) fn render_session_rename(
        &self,
        r: &Rename,
        list: &wire::SessionList,
        card: Stateful<Div>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let valid = r.valid(cx);
        let button = |label| {
            crate::tabs::picker::button(ui, label)
                .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
        };
        card.child(
            div()
                .flex()
                .gap_3()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(crate::theme::pane_text(cx))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(tr("Rename session")),
                )
                .child(session_title(list.entries[r.index].id)),
        )
        .child(r.name.clone())
        .when_some(r.error.as_ref(), |s, error| {
            s.child(div().text_color(rgb(ui.error)).child(error.clone()))
        })
        .child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(crate::theme::pane_text(cx))
                        .text_color(rgb(if valid { ui.muted } else { ui.warning }))
                        .child(tr(if valid {
                            "Leave blank to restore the default name."
                        } else {
                            "Use one line of up to 128 UTF-8 bytes."
                        })),
                )
                .child(
                    button("Cancel")
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.cancel_rename(w, cx))),
                )
                .child(
                    button("Save")
                        .when(!valid, |s| s.opacity(0.5).cursor_default())
                        .when(valid, |s| {
                            s.bg(rgb(ui.accent))
                                .text_color(rgb(ui.on_accent))
                                .hover(|s| s.bg(rgb(ui.accent_hover)))
                                .on_click(
                                    cx.listener(|tabs, _, w, cx| tabs.save_session_name(w, cx)),
                                )
                        }),
                ),
        )
    }
}

#[test]
fn the_picker_identifies_the_pty_number() {
    assert_eq!(session_title(129), "Session (PTY) 129");
}
