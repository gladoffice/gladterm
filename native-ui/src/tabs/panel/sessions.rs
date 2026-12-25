//! Search and marks refer to stable indexes in one picker snapshot. A filtered
//! batch never reaches hidden rows, even when all marked rows are hidden.
use super::{Batch, Route, Sessions, Tabs, wire};
use crate::tabs::control::ask::agent_title;
use crate::tabs::dialog::{Dialog, Outcome, Prompt};
use crate::{
    chat_view::{Draft, TextEdit},
    context_menu::matches_shortcut,
    i18n::{msg, tr},
    tabs::{search_window::memory, session_name, session_title, tip},
    theme::Theme,
};
use gpui::{
    App, Context, Div, Entity, KeyDownEvent, Modifiers, Role, ScrollHandle, SharedString,
    Subscription, Window, div, prelude::*, px, rgb,
};
use std::collections::HashSet;

mod filter;

pub(crate) fn entry_name(entry: &wire::Entry) -> String {
    let folder = entry.folder().map(String::as_str);
    session_name(entry.id, entry.name.as_deref(), folder)
}

/// What ends: the name in the list, the number, the folder and the process.
pub(super) fn summary(entry: &wire::Entry) -> String {
    let state = if entry.exit.is_some() {
        tr("Finished").to_owned()
    } else {
        format!("PID  {}", entry.pid)
    };
    format!("{}    ·    {state}", entry_name(entry))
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
    pub(super) focus: gpui::FocusHandle,
    pub(super) search: Entity<Draft>,
    query: String,
    _subscription: Subscription,
    filters: Filters,
    menu: Option<Menu>,
    pub(super) expanded: bool,
    folded: HashSet<String>,
    items: Vec<Item>,
    pub rows: Vec<usize>,
    pub cursor: usize,
    // Only an explicit uncheck returns to all visible rows. A refresh can
    // remove the last marked session, leaving an empty selection.
    pub(super) marked: Option<HashSet<usize>>,
    pub scroll: ScrollHandle,
}

// Scrolling counts project headings, but selection and batch actions only see rows.
enum Item {
    Heading { title: String, count: usize },
    Row(usize),
}

impl Picker {
    pub(super) fn new(
        list: &wire::SessionList,
        selected: usize,
        focus: gpui::FocusHandle,
        cx: &mut Context<Tabs>,
    ) -> Self {
        let search = cx.new(|cx| Draft::pane_field(Self::placeholder(), cx));
        let subscription = cx.observe(&search, |tabs, field, cx| {
            let query = field.read(cx).text().trim().to_lowercase();
            if let Some(Sessions {
                list,
                picker,
                parked,
                ..
            }) = &mut tabs.sessions.view
                && let Some(picker) = std::iter::once(picker)
                    .chain(parked.values_mut())
                    .find(|p| p.search == field)
                && !picker.composing(cx)
                && picker.query != query
            {
                picker.query = query;
                picker.expanded = false;
                picker.filter_rows(list);
                cx.notify();
            }
        });
        let scroll = ScrollHandle::new();
        let mut picker = Self {
            focus,
            search,
            query: String::new(),
            _subscription: subscription,
            filters: Filters::grouped(&memory::grouping(cx)),
            menu: None,
            expanded: false,
            folded: HashSet::new(),
            rows: Vec::new(),
            items: Vec::new(),
            cursor: selected,
            marked: None,
            scroll,
        };
        picker.filter_rows(list);
        picker.select(selected);
        picker
    }

    fn placeholder() -> &'static str {
        tr("Name, project, program or ID    Ctrl+F")
    }

    pub(super) fn translate(&self, cx: &mut App) {
        self.search.update(cx, |field, cx| {
            if let Some(field) = &mut field.composer {
                field.placeholder = Self::placeholder().into();
            }
            cx.notify();
        });
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.search.read(cx).composing()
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

    pub(super) fn attach_label(&self) -> &'static str {
        if self.marked.is_some() {
            "Attach selected"
        } else {
            "Attach available"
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

    /// A folded group that is gone must not count as a filter.
    fn unfold_missing(&mut self, list: &wire::SessionList) {
        if !self.folded.is_empty() {
            let groups: HashSet<_> = list
                .entries
                .iter()
                .filter_map(|e| self.filters.group(e))
                .collect();
            self.folded.retain(|title| groups.contains(title));
        }
    }

    /// Sessions are somewhere else now. The rows keep their numbers.
    pub(super) fn moved(&mut self, list: &wire::SessionList) {
        self.unfold_missing(list);
        self.rebuild(list);
    }

    /// Whether the pointer is over the rows or the keyboard is in the pane.
    pub(super) fn in_use(&self, w: &Window, cx: &App) -> bool {
        (w.is_window_active() && self.focus.contains_focused(w, cx))
            || (w.is_window_hovered() && self.scroll.bounds().contains(&w.mouse_position()))
    }

    pub(super) fn refresh(&mut self, old: &wire::SessionList, new: &wire::SessionList) {
        let selected = self.rows.get(self.cursor).map(|&i| old.entries[i].id);
        self.unfold_missing(new);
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

    fn chip(
        ui: crate::theme::UiColors,
        id: &'static str,
        label: &'static str,
        active: bool,
    ) -> gpui::Stateful<Div> {
        crate::button::button(id, tr(label))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(26.))
            .rounded_md()
            .bg(rgb(if active { ui.selected } else { ui.control }))
            .text_color(rgb(if active { ui.link } else { ui.text }))
            .hover(|s| s.bg(rgb(ui.hover)))
    }

    pub(super) fn search_row(&self, short: bool, cx: &Context<Tabs>) -> Div {
        let ui = Theme::get(cx).ui();
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                Self::chip(
                    ui,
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
                    Self::chip(ui, "clear-session-search", "Clear", false)
                        .child(crate::icon!("x", 15.))
                        .tooltip(tip(tr("Clear")))
                        .on_click(cx.listener(|tabs, _, w, cx| {
                            if let Some(Sessions { picker, .. }) = &tabs.sessions.view
                                && !picker.composing(cx)
                            {
                                picker
                                    .search
                                    .update(cx, |field, cx| field.set_text(String::new(), cx));
                                w.focus(&tabs.sessions.focus, cx);
                            }
                        })),
                )
            })
            .flex_none()
            .when(short, |row| {
                let open = self.expanded || self.menu.is_some();
                let hint = if open {
                    tr("Esc   Close").to_owned()
                } else {
                    format!(
                        "{} · {} · {}",
                        tr("Filter sessions"),
                        tr(self.attach_label()),
                        tr(self.end_label())
                    )
                };
                row.child(
                    Self::chip(
                        ui,
                        "session-controls-toggle",
                        "Filter sessions",
                        self.filters.filtered(),
                    )
                    .aria_expanded(open)
                    .aria_label(hint.clone())
                    .tooltip(tip(hint))
                    .child(if open {
                        crate::icon!("chevron-up", 15.)
                    } else {
                        crate::icon!("chevron-down", 15.)
                    })
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        if let Some(s) = &mut tabs.sessions.view {
                            s.picker.expanded = !open;
                            s.picker.menu = None;
                            w.focus(&tabs.sessions.focus, cx);
                            cx.notify();
                        }
                    })),
                )
            })
    }

    pub(super) fn filters_row(&self, cx: &Context<Tabs>) -> Div {
        let ui = Theme::get(cx).ui();
        let mut bar = div().flex().flex_none().flex_wrap().gap_1();
        for (field, key) in FIELDS {
            let mut label = self.filters.label(field);
            if field == Field::Sort {
                label = msg("Sort by {}", &[&label]);
            }
            let expanded = self.menu.as_ref().is_some_and(|m| m.field == field);
            let active = self.filters.active(field) || expanded;
            bar = bar.child(
                crate::button::button(("session-chip", field as usize), label.clone())
                    .aria_expanded(expanded)
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .max_w(px(240.))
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
                    .on_click(cx.listener(move |tabs, _, w, cx| tabs.toggle_menu(field, w, cx))),
            );
            if field == Field::Sort {
                bar = bar.child(
                    Self::chip(ui, "reverse-order", "Reverse sort order    I", false)
                        .child(if self.filters.reversed() {
                            crate::icon!("arrow-down", 15.)
                        } else {
                            crate::icon!("arrow-up", 15.)
                        })
                        .tooltip(tip(tr("Reverse sort order    I")))
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.reverse_sessions(w, cx))),
                );
            }
        }
        bar
    }

    pub(super) fn options(
        &self,
        list: &wire::SessionList,
        cx: &Context<Tabs>,
    ) -> Option<gpui::Stateful<Div>> {
        let menu = self.menu.as_ref()?;
        let ui = Theme::get(cx).ui();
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
                if let Some(s) = &mut tabs.sessions.view {
                    s.picker.menu = None;
                    cx.notify();
                }
            }));
        for (i, (label, checked)) in self.filters.items(menu.field, list).into_iter().enumerate() {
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

        Some(
            options
                .min_h_0()
                .children(crate::scrollbar::vertical(&menu.scroll, cx)),
        )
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
        if let Some(Sessions { picker, .. }) = &mut self.sessions.view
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
            w.focus(&self.sessions.focus, cx);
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
        if let Some(Sessions { picker, list, .. }) = &mut self.sessions.view
            && let Some(menu) = &mut picker.menu
        {
            picker.filters.choose(field, index, &list.entries);
            menu.cursor = index;
            if close || matches!(field, Field::Group | Field::Sort) {
                picker.menu = None;
            }
            if field == Field::Group {
                memory::remember_grouping(picker.filters.grouping(), cx);
            }
            if field == Field::Sort {
                picker.rebuild(list);
                picker.reveal();
            } else {
                picker.filter_rows(list);
            }
            w.focus(&self.sessions.focus, cx);
            cx.notify();
        }
    }

    fn reverse_sessions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Sessions { picker, list, .. }) = &mut self.sessions.view
            && !picker.composing(cx)
        {
            picker.filters.reverse();
            picker.rebuild(list);
            picker.reveal();
            w.focus(&self.sessions.focus, cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_sessions(
        &mut self,
        index: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Sessions { picker, .. }) = &mut self.sessions.view
            && !picker.composing(cx)
        {
            picker.toggle(index);
            if let Some(i) = index
                && let Some(row) = picker.rows.iter().position(|&n| n == i)
            {
                picker.cursor = row;
            }
            w.focus(&self.sessions.focus, cx);
            cx.notify();
        }
    }

    pub(super) fn session_key(
        &mut self,
        e: &KeyDownEvent,
        short: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use gladterm_control::Action as Cmd;
        let Some(Sessions { picker, list, .. }) = &mut self.sessions.view else {
            return;
        };
        // On the bars only the keys that press a button come here.
        if !w.is_window_active()
            || crate::button::walking(w, cx)
            || crate::platform::input::types_character(e, cx)
            || picker.composing(cx)
        {
            return;
        }
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let plain = mods == Modifiers::default();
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
        if let Some(cmd @ (Cmd::NewTab | Cmd::Sessions)) = self.keys.lookup(&e.keystroke) {
            cx.stop_propagation();
            if e.is_held {
                return;
            }
            return if cmd == Cmd::NewTab {
                self.open_session(None, w, cx)
            } else {
                self.close_sessions(w, cx)
            };
        }
        let focused = picker.search.read(cx).focus.is_focused(w);
        // The compact controls temporarily replace the list. Never open or
        // end a hidden row, and keep focus here when returning to the list.
        let current = if short && picker.expanded {
            if plain && key == "escape" {
                picker.expanded = false;
                cx.notify();
                cx.stop_propagation();
                return;
            }
            None
        } else {
            picker.rows.get(picker.cursor).copied()
        };
        if !list.entries.is_empty() && mods == Modifiers::secondary_key(cx) && key == "f" {
            w.focus(&picker.search.read(cx).focus.clone(), cx);
            picker
                .search
                .update(cx, |s, cx| s.edit(TextEdit::SelectAll, w, cx));
        } else if key == "tab" && (plain || mods == Modifiers::shift()) {
            picker.filters.cycle_status(!plain);
            picker.filter_rows(list);
            w.focus(&self.sessions.focus, cx);
            cx.notify();
        } else if !e.is_held
            // Option+Delete deletes a word in a text field of macOS.
            && !(cfg!(target_os = "macos") && focused && key == "delete")
            && let Some(keys) = ["Alt+A", "Alt+Delete"]
                .into_iter()
                .find(|keys| matches_shortcut(e, keys))
        {
            self.request_batch(
                if keys == "Alt+A" {
                    Batch::Attach
                } else {
                    Batch::EndAll
                },
                w,
                cx,
            );
        } else if focused && plain && key == "escape" {
            w.focus(&self.sessions.focus, cx);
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
        } else if plain && matches!(key, "left" | "right") && !focused {
            // Fold the group of the selected row, or open all of them.
            if key == "right" {
                picker.folded.clear();
            } else if let Some(title) = current.and_then(|i| picker.filters.group(&list.entries[i]))
            {
                picker.folded.insert(title);
            }
            picker.rebuild(list);
            picker.reveal();
            cx.notify();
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
        } else if plain {
            match key {
                "a" if !e.is_held
                    && self
                        .sessions
                        .view
                        .as_ref()
                        .and_then(|s| self.access_target(&s.route, &s.list, cx))
                        .is_some() =>
                {
                    self.change_access(w, cx)
                }
                "f5" => self.update_sessions(true, cx),
                "escape" if !e.is_held => self.close_sessions(w, cx),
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
        narrow: bool,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let rows = div()
            // Another computer has sessions with the same numbers. A press on
            // one must not end as a click on the other.
            .id(format!("session-list-{}", list.instance))
            .role(Role::List)
            .aria_label(tr("Sessions"))
            .flex_1()
            .min_h_0()
            // The scrollbar runs in the margin of the pane, beside the buttons.
            .mr(px(-8.))
            .pr(px(12.))
            .overflow_y_scroll()
            // Rows that wait for the pointer to leave can move now.
            .on_hover(cx.listener(|tabs, inside: &bool, _, cx| {
                let view = tabs.sessions.view.as_ref();
                if !inside && view.is_some_and(|s| !s.moved.is_empty()) {
                    cx.notify();
                }
            }))
            .track_scroll(&picker.scroll);
        if picker.items.is_empty() {
            let ui = Theme::get(cx).ui();
            return rows.child(div().py_2().text_color(rgb(ui.muted)).child(tr(
                "No matching sessions. Clear the search or change the filter.",
            )));
        }
        // The arrow keys of the list reach its rows.
        rows.children(picker.items.iter().enumerate().map(|(index, item)| {
            crate::button::out_of_reach(|| match item {
                Item::Row(row) => self
                    .session_row(route, list, picker, *row, cx)
                    .render(narrow, cx),
                Item::Heading { title, count } => {
                    let folded = picker.folded.contains(title);
                    let path = picker.filters.by_path();
                    session_heading(index, title.clone(), *count, folded, path, cx)
                }
            })
        }))
        .children(crate::scrollbar::vertical(&picker.scroll, cx))
    }

    fn session_row(
        &self,
        route: &Route,
        list: &wire::SessionList,
        picker: &Picker,
        row: usize,
        cx: &Context<Self>,
    ) -> SessionRow {
        let ui = Theme::get(cx).ui();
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
            .or(entry.agent.as_deref().map(agent_title))
            .or(entry.program.as_deref());
        let session = session_title(entry.id);
        let title = entry.name.as_deref().unwrap_or(&session);
        let state = if entry.exit.is_some() {
            tr("Finished").to_owned()
        } else {
            format!("PID {}", entry.pid)
        };
        let mark = entry
            .agent
            .as_deref()
            .and_then(|name| crate::icons::agent_mark(name, 18.))
            .or_else(|| chat.map(|c| c.harness.mark(18.)));
        let workspace = entry.workspace.as_deref();
        let join = |parts: &[Option<&str>]| {
            let parts: Vec<_> = parts.iter().copied().flatten().collect();
            parts.join("  ·  ")
        };
        let subtitle = join(&[Some(filter::folder(entry)), Some(&state), workspace]);
        let directory = filter::directory(entry);
        let description = join(&[
            entry.name.is_some().then_some(session.as_str()),
            program,
            Some(&directory),
            Some(&state),
            workspace,
        ]);
        let id = entry.id.to_string();
        // A logo already names the program.
        let note = join(&[
            entry.name.is_some().then_some(id.as_str()),
            program.filter(|_| mark.is_none()),
        ]);
        let label = entry.name.clone().unwrap_or(id);
        let action = match tab {
            Some(t) if Some(t) == self.current => "Current",
            Some(_) => "Switch",
            None if entry.controlled => "Watch",
            None if entry.exit.is_some() => "View",
            None => "Attach",
        };
        let warning = tab.is_none() && entry.controlled;
        let (status, color) = crate::tabs::board::status(entry.state, ui);
        let checked = picker
            .marked
            .as_ref()
            .is_some_and(|marked| marked.contains(&i));
        SessionRow {
            instance: list.instance.clone().into(),
            id: entry.id,
            title: title.to_owned(),
            label,
            note,
            subtitle,
            description,
            action,
            status,
            color,
            mark: mark.zip(program.map(str::to_owned)),
            named: entry.name.is_some(),
            finished: entry.exit.is_some(),
            can_end: self.can_end(tab, entry, &list.instance, cx),
            draft,
            warning,
            checked,
            selected: row == picker.cursor,
            menu_open: picker.menu.is_some(),
        }
    }
}

fn session_heading(
    index: usize,
    title: String,
    count: usize,
    folded: bool,
    path: bool,
    cx: &Context<Tabs>,
) -> gpui::Stateful<Div> {
    let ui = Theme::get(cx).ui();
    crate::button::button(("session-group", index), title.clone())
        .aria_expanded(!folded)
        .aria_description(count.to_string())
        .flex()
        .items_center()
        .gap_1()
        .h(px(32.))
        .px_1()
        .rounded_md()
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
        .child(if path {
            crate::tabs::toolbar::path_end(title.clone())
        } else {
            div().min_w_0().truncate().child(title.clone())
        })
        .child(div().text_color(rgb(ui.muted)).child(count.to_string()))
        .on_click(cx.listener(move |tabs, _, w, cx| {
            if let Some(Sessions { picker, list, .. }) = &mut tabs.sessions.view {
                if !picker.folded.remove(&title) {
                    picker.folded.insert(title.clone());
                }
                picker.rebuild(list);
                w.focus(&tabs.sessions.focus, cx);
                cx.notify();
            }
        }))
}

// One list entry, resolved against this window's tabs and drafts.
struct SessionRow {
    instance: SharedString,
    id: u64,
    title: String,
    label: String,
    /// The number of a named session and a program without a logo.
    note: String,
    subtitle: String,
    description: String,
    action: &'static str,
    status: &'static str,
    color: u32,
    mark: Option<(Div, String)>,
    named: bool,
    finished: bool,
    can_end: bool,
    draft: bool,
    warning: bool,
    checked: bool,
    selected: bool,
    menu_open: bool,
}

// Rows hold the service and the session ID. The list can change, also to that of
// another computer, before a click arrives.
fn row_index(tabs: &Tabs, instance: &str, id: u64) -> Option<usize> {
    let list = &tabs.sessions.view.as_ref()?.list;
    (list.instance == instance).then(|| list.index_of(id))?
}

impl SessionRow {
    fn render(self, narrow: bool, cx: &Context<Tabs>) -> gpui::Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let end = self.can_end.then(|| self.end_actions(cx));
        let Self {
            instance,
            id,
            title,
            label,
            note,
            subtitle,
            description,
            action,
            status,
            color,
            mark,
            named,
            draft,
            warning,
            checked,
            selected,
            menu_open,
            ..
        } = self;
        let open = instance.clone();
        let detail = if narrow {
            format!("{} · {status} · {description}", tr(action))
        } else {
            description
        };
        let mut spoken = if narrow {
            detail.clone()
        } else {
            format!("{} · {status} · {detail}", tr(action))
        };
        if draft {
            spoken = format!("{spoken} · {}", tr("Draft"));
        }
        div()
            .id(("session-row", id))
            .role(Role::ListItem)
            .aria_label(title.clone())
            .aria_description(spoken)
            .aria_selected(selected)
            .when(selected && !menu_open, |s| s.aria_active_descendant())
            .flex()
            .items_center()
            .h((crate::theme::pane_text(cx) * 2. + px(14.)).max(px(48.)))
            .rounded_md()
            .px_1()
            .gap_1()
            .text_size(crate::theme::pane_text(cx))
            .when(selected, |s| s.bg(rgb(ui.selected)))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ui.hover)))
            .on_click(cx.listener(move |tabs, _, w, cx| {
                if let Some(i) = row_index(tabs, &open, id)
                    && let Some(s) = &mut tabs.sessions.view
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
                    .aria_description(title.clone())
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
                        if let Some(i) = row_index(tabs, &instance, id) {
                            tabs.toggle_sessions(Some(i), w, cx);
                        }
                    })),
            )
            .children(mark.map(|(mark, program)| {
                div()
                    .id(("session-program", id))
                    .flex_none()
                    .child(mark)
                    .tooltip(tip(program))
            }))
            .child(
                div()
                    .id(("session-name", id))
                    .min_w_0()
                    .flex_1()
                    .line_height(crate::theme::pane_text(cx) + px(4.))
                    .tooltip(tip(format!("{title}  ·  {detail}")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .overflow_hidden()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .when(!named, |s| s.flex_none())
                                    // The name keeps its room before the state.
                                    .when(named && narrow, |s| {
                                        s.flex_1().min_w(crate::theme::pane_text(cx) * 5.)
                                    })
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(label),
                            )
                            .when(!(named && narrow), |s| {
                                s.child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .truncate()
                                        .text_color(rgb(ui.muted))
                                        .when(!narrow, |s| s.child(note)),
                                )
                            })
                            .child(crate::icon!("circle-fill", 7.).text_color(rgb(color)))
                            .child(
                                div()
                                    .text_color(rgb(color))
                                    .map(|s| {
                                        if narrow {
                                            s.min_w_0().truncate()
                                        } else {
                                            s.flex_none()
                                        }
                                    })
                                    .child(status),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_color(rgb(if narrow && warning {
                                ui.warning
                            } else {
                                ui.muted
                            }))
                            .child(crate::icon!("folder", 14.))
                            .child(div().min_w_0().truncate().child(subtitle))
                            .when(narrow && draft, |s| {
                                s.child(
                                    div()
                                        .flex_none()
                                        .text_color(rgb(ui.warning))
                                        .child(tr("Draft")),
                                )
                            }),
                    ),
            )
            .when(!narrow, |row| {
                row.when(draft, |s| {
                    s.child(
                        div()
                            .text_size(crate::theme::pane_text(cx))
                            .text_color(rgb(ui.warning))
                            .child(tr("Draft")),
                    )
                })
                .child(
                    div()
                        .id(("session-action", id))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(23.))
                        .text_color(rgb(if warning { ui.warning } else { ui.link }))
                        .tooltip(tip(tr(action)))
                        .child(match action {
                            "Current" => crate::icon!("check", 15.),
                            "Switch" => crate::icon!("arrow-right", 15.),
                            "Watch" => crate::icon!("eye", 15.),
                            "View" => crate::icon!("file-text", 15.),
                            _ => crate::icon!("corner-down-left", 15.),
                        }),
                )
            })
            .children(end.into_iter().flatten())
    }

    fn end_actions(&self, cx: &Context<Tabs>) -> [gpui::Stateful<Div>; 2] {
        let ui = Theme::get(cx).ui();
        let id = self.id;
        let instance = self.instance.clone();
        let rename = instance.clone();
        let end_label = if self.finished {
            "Remove session"
        } else {
            "End session"
        };
        [
            div()
                .id(("session-rename", id))
                .role(Role::Button)
                .aria_label(tr("Rename session"))
                .aria_description(self.title.clone())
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
                    if let Some(i) = row_index(tabs, &rename, id) {
                        tabs.rename_session(i, w, cx);
                    }
                })),
            div()
                .id(("end-session", id))
                .role(Role::Button)
                .aria_label(tr(end_label))
                .aria_description(self.title.clone())
                .rounded_md()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(23.))
                .bg(rgb(ui.danger))
                .hover(|s| s.bg(rgb(ui.danger_hover)))
                .text_color(rgb(ui.error))
                .tooltip(tip(tr(end_label)))
                // A cross would look like closing a tab, which can keep the program.
                .child(crate::icon!("trash", 15.))
                .on_click(cx.listener(move |tabs, _, w, cx| {
                    cx.stop_propagation();
                    if let Some(i) = row_index(tabs, &instance, id) {
                        tabs.confirm_end(i, w, cx);
                    }
                })),
        ]
    }
}

impl Tabs {
    fn rename_session(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.sessions.view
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
        let id = entry.id;
        let instance = list.instance.clone();
        let route = route.clone();
        let value = entry.name.clone().unwrap_or_default();
        let parent = cx.weak_entity();
        w.focus(&self.sessions.focus, cx);
        w.set_window_title(tr("GladTerm · Rename session"));
        Dialog::open(
            tr("Rename session"),
            format!(
                "{}   ·   {}",
                entry_name(entry),
                tr("Leave blank to restore the default name.")
            ),
            Prompt::Input {
                label: tr("Name"),
                action: tr("Save"),
                select: value.len(),
                value,
            },
            w,
            cx,
            move |input, dialog, _, cx| {
                let name = input.unwrap();
                anyhow::ensure!(
                    name.trim().len() <= 128 && !name.chars().any(char::is_control),
                    tr("Use one line of up to 128 UTF-8 bytes.")
                );
                parent.update(cx, |tabs, cx| {
                    tabs.save_session_name(
                        &route,
                        instance.clone(),
                        id,
                        name.trim().to_owned(),
                        dialog,
                        cx,
                    )
                })?;
                Ok(Outcome::Pending)
            },
        );
    }

    fn save_session_name(
        &self,
        route: &Route,
        instance: String,
        id: u64,
        name: String,
        dialog: gpui::WeakEntity<Dialog>,
        cx: &mut Context<Self>,
    ) {
        let path = route.path().to_owned();
        let attached = self
            .session_index(route, &instance, id, cx)
            .map(|i| self.pages[i].1.read(cx).view.rename(&name));
        let updated = (!name.is_empty()).then(|| name.clone());
        let service = instance.clone();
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
        cx.spawn(async move |this, cx| {
            let result = job.await.map_err(|reason| {
                msg(
                    "Cannot rename this session. Press Esc and refresh with F5. {}",
                    &[&tr(&reason)],
                )
            });
            let _ = this.update(cx, |tabs, cx| {
                if result.is_ok()
                    && let Some(index) = row_index(tabs, &service, id)
                    && let Some(sessions) = &mut tabs.sessions.view
                {
                    sessions.list.entries[index].name = updated;
                    sessions.rebuild_pickers();
                    sessions.picker.select(index);
                    let sessions = tabs.sessions.view.as_ref().unwrap();
                    tabs.note_sessions(&sessions.route, &sessions.list, cx);
                }
                Dialog::finish(dialog, result, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[test]
fn the_end_question_names_the_session_and_its_folder() {
    let mut entry = wire::Entry {
        state: crate::overview::State::Running,
        id: 2,
        name: Some("dev server".into()),
        workspace: None,
        directory: Some("/home/sam/work/shop".into()),
        current: None,
        project: None,
        program: None,
        agent: None,
        pid: 96,
        exit: None,
        controlled: false,
    };
    assert_eq!(
        summary(&entry),
        "dev server · Session (PTY) 2 · shop    ·    PID  96"
    );
    entry.name = None;
    entry.exit = Some("0".into());
    assert_eq!(summary(&entry), "Session (PTY) 2 · shop    ·    Finished");
}
