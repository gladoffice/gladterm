//! Search and marks refer to stable indexes in one picker snapshot. A filtered
//! batch never reaches hidden rows, even when all marked rows are hidden.
use super::{Batch, Panel, Route, Tabs, wire};
use crate::{
    i18n::{msg, tr},
    reader::{Draft, TextEdit},
    tabs::tip,
    theme::Theme,
};
use gpui::{
    App, Context, Div, Entity, KeyDownEvent, Modifiers, ScrollHandle, Subscription, Window, div,
    prelude::*, px, rgb,
};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Available,
    Running,
    Finished,
}

impl Filter {
    fn label(self) -> &'static str {
        tr(match self {
            Self::All => "All",
            Self::Available => "Available",
            Self::Running => "Running",
            Self::Finished => "Finished",
        })
    }
}

pub(in crate::tabs) struct Picker {
    pub(super) search: Entity<Draft>,
    query: String,
    _subscription: Subscription,
    filter: Filter,
    pub grouped: bool,
    pub rows: Vec<usize>,
    pub cursor: usize,
    pub marked: HashSet<usize>,
    pub scroll: ScrollHandle,
    pub(super) rename: Option<Rename>,
}

pub(super) struct Rename {
    index: usize,
    name: Entity<Draft>,
    _subscription: Subscription,
    error: Option<String>,
}

fn field(placeholder: String, cx: &mut Context<Tabs>) -> Entity<Draft> {
    cx.new(|cx| {
        let mut field = Draft::new(cx);
        field.composer = Some(gladterm_plugin::Composer {
            rows: 1,
            monospace: false,
            side: false,
            label: String::new(),
            placeholder,
        });
        field
    })
}

pub(super) fn project(entry: &wire::Entry) -> &str {
    entry
        .workspace
        .as_deref()
        .or(entry.directory.as_deref())
        .unwrap_or_else(|| tr("Default"))
}

impl Picker {
    pub(super) fn new(count: usize, selected: usize, cx: &mut Context<Tabs>) -> Self {
        let search = field(tr("Name, project, program or ID    Ctrl+F").into(), cx);
        let subscription = cx.observe(&search, |tabs, field, cx| {
            let query = field.read(cx).text().trim().to_lowercase();
            if let Some(Panel::Sessions {
                list,
                picker,
                confirming: None,
                ..
            }) = &mut tabs.panel
                && !picker.composing(cx)
                && picker.query != query
            {
                picker.query = query;
                picker.filter_rows(list);
                cx.notify();
            }
        });
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(selected);
        Self {
            search,
            query: String::new(),
            _subscription: subscription,
            filter: Filter::All,
            grouped: false,
            rows: (0..count).collect(),
            cursor: selected,
            marked: HashSet::new(),
            scroll,
            rename: None,
        }
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.rename
            .as_ref()
            .map_or(&self.search, |r| &r.name)
            .read(cx)
            .composing()
    }

    pub(super) fn filtered(&self) -> bool {
        self.filter != Filter::All || !self.query.is_empty()
    }

    pub(super) fn end_label(&self) -> &'static str {
        if !self.marked.is_empty() {
            "End selected"
        } else if self.filtered() {
            "End filtered"
        } else {
            "End all"
        }
    }

    fn filter_rows(&mut self, list: &wire::SessionList) {
        let query = &self.query;
        self.rows.clear();
        for (i, e) in list.entries.iter().enumerate() {
            let include = match self.filter {
                Filter::All => true,
                Filter::Running => e.exit.is_none(),
                Filter::Finished => e.exit.is_some(),
                Filter::Available => e.exit.is_none() && !e.controlled,
            };
            if !include {
                continue;
            }
            if !query.is_empty()
                && !e.id.to_string().contains(query)
                && ![&e.name, &e.workspace, &e.directory, &e.program, &e.agent]
                    .into_iter()
                    .filter_map(|s| s.as_deref())
                    .any(|s| s.to_lowercase().contains(query))
            {
                continue;
            }
            self.rows.push(i);
        }
        if self.grouped {
            self.rows.sort_by_key(|&i| project(&list.entries[i]));
        }
        self.cursor = 0;
        self.scroll.scroll_to_item(0);
    }

    fn all_checked(&self) -> bool {
        !self.rows.is_empty() && self.rows.iter().all(|i| self.marked.contains(i))
    }

    fn toggle(&mut self, index: Option<usize>) {
        if let Some(i) = index {
            if !self.marked.insert(i) {
                self.marked.remove(&i);
            }
        } else if self.all_checked() {
            for i in &self.rows {
                self.marked.remove(i);
            }
        } else {
            self.marked.extend(&self.rows);
        }
    }

    pub(super) fn controls(&self, cx: &Context<Tabs>) -> Div {
        let ui = Theme::get(cx).ui();
        let chip = |name: &'static str, active: bool| {
            div()
                .id(name)
                .flex_none()
                .cursor_pointer()
                .rounded_md()
                .px_2()
                .py_1()
                .bg(rgb(if active { ui.selected } else { ui.control }))
                .text_color(rgb(if active { ui.link } else { ui.text }))
                .hover(|s| s.bg(rgb(ui.hover)))
                .child(name)
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .text_size(px(13.))
            .child(
                chip(
                    if self.all_checked() { "☑" } else { "☐" },
                    !self.marked.is_empty(),
                )
                .text_size(px(17.))
                .tooltip(tip(tr("Select visible sessions    Ctrl+A")))
                .on_click(cx.listener(|tabs, _, w, cx| tabs.toggle_sessions(None, w, cx))),
            )
            .child(
                div()
                    .id("session-search")
                    .min_w_0()
                    .flex_1()
                    .tooltip(tip(tr("Filter sessions")))
                    .child(self.search.clone()),
            )
            .when(!self.search.read(cx).text().is_empty(), |row| {
                row.child(
                    chip("×", false)
                        .tooltip(tip(tr("Clear")))
                        .on_click(cx.listener(|tabs, _, w, cx| {
                            if let Some(Panel::Sessions { picker, .. }) = &tabs.panel
                                && !picker.composing(cx)
                            {
                                picker
                                    .search
                                    .update(cx, |field, cx| field.set_text(String::new(), cx));
                                w.focus(&tabs.panel_focus, cx);
                            }
                        })),
                )
            })
            .child(
                chip(self.filter.label(), self.filter != Filter::All)
                    .tooltip(tip(tr("Cycle status filters    Tab")))
                    .on_click(
                        cx.listener(|tabs, _, w, cx| tabs.filter_sessions(false, false, w, cx)),
                    ),
            )
            .child(
                chip(tr("Projects"), self.grouped)
                    .tooltip(tip(tr("Group by project    G")))
                    .on_click(
                        cx.listener(|tabs, _, w, cx| tabs.filter_sessions(true, false, w, cx)),
                    ),
            )
    }
}

impl Tabs {
    fn filter_sessions(
        &mut self,
        group: bool,
        reverse: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Panel::Sessions { picker, list, .. }) = &mut self.panel
            && !picker.composing(cx)
        {
            if group {
                picker.grouped = !picker.grouped;
            } else {
                let filters = [
                    Filter::All,
                    Filter::Available,
                    Filter::Running,
                    Filter::Finished,
                ];
                let next = (picker.filter as usize + if reverse { filters.len() - 1 } else { 1 })
                    % filters.len();
                picker.filter = filters[next];
            }
            picker.filter_rows(list);
            w.focus(&self.panel_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_sessions(
        &mut self,
        index: Option<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Panel::Sessions { picker, .. }) = &mut self.panel
            && !picker.composing(cx)
        {
            picker.toggle(index);
            if let Some(i) = index
                && let Some(row) = picker.rows.iter().position(|&n| n == i)
            {
                picker.cursor = row;
            }
            w.focus(&self.panel_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn session_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        use gladterm_control::Action as Cmd;
        let Some(Panel::Sessions { picker, list, .. }) = &mut self.panel else {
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
        let focused = picker.search.read(cx).focus.is_focused(w);
        let current = picker.rows.get(picker.cursor).copied();
        if !list.entries.is_empty() && mods == Modifiers::secondary_key(cx) && key == "f" {
            w.focus(&picker.search.read(cx).focus.clone(), cx);
            picker
                .search
                .update(cx, |s, cx| s.edit(TextEdit::SelectAll, w, cx));
        } else if key == "tab" && (plain || mods == Modifiers::shift()) {
            self.filter_sessions(false, !plain, w, cx);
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
            w.focus(&self.panel_focus, cx);
        } else if focused && !(plain && matches!(key, "up" | "down" | "enter" | "f2")) {
            return;
        } else if !focused && mods == Modifiers::secondary_key(cx) && key == "a" {
            self.toggle_sessions(None, w, cx);
        } else if plain && !e.is_held && key == "g" {
            self.filter_sessions(true, false, w, cx);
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
                    picker.scroll.scroll_to_item(picker.cursor);
                    cx.notify();
                }
                _ if e.is_held => {}
                "space" => self.toggle_sessions(Some(i), w, cx),
                "f2" => self.rename_session(i, w, cx),
                "delete" => self.confirm_end(i, w, cx),
                _ => self.choose(i, key == "w", w, cx),
            }
        } else {
            match self.keys.lookup(&e.keystroke) {
                Some(Cmd::Settings) => self.preferences(w, cx),
                Some(Cmd::Hosts) => self.open_hosts(w, cx),
                Some(Cmd::NewTab) => self.open(None, w, cx),
                _ if plain => match key {
                    "r" => self.restore(w, cx),
                    "f5" => self.browse(w, cx),
                    "escape" => self.show(w, cx),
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
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let mut rows = div()
            .id("session-list")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&picker.scroll);
        if picker.rows.is_empty() {
            return rows.child(div().py_2().text_color(rgb(ui.muted)).child(tr(
                "No matching sessions. Clear the search or change the filter.",
            )));
        }
        let mut last = None;
        for (row, &i) in picker.rows.iter().enumerate() {
            let entry = &list.entries[i];
            let tab = self.session_index(route, entry.id, cx);
            let draft = self.kept_draft(&list.instance, entry.id)
                || tab.is_some_and(|t| self.pages[t].1.read(cx).reader.has_draft(cx));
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
            let session = msg("Session {}", &[&entry.id]);
            let title = entry.name.as_deref().unwrap_or(&session);
            let state = if entry.exit.is_some() {
                tr("Finished").to_owned()
            } else {
                format!("PID {}", entry.pid)
            };
            let project = project(entry);
            let mut details = vec![];
            if entry.name.is_some() {
                details.push(session.as_str());
            }
            if let Some(program) = program {
                details.push(program);
            }
            details.push(&state);
            if !picker.grouped {
                details.push(project);
            }
            let details = details.join("  ·  ");
            let action = match tab {
                Some(t) if t == self.current => "Current",
                Some(_) => "Switch",
                None if entry.controlled => "Watch",
                None if entry.exit.is_some() => "View",
                None => "Attach",
            };
            let checked = picker.marked.contains(&i);
            let cell = div()
                .id(("session-row", i))
                .flex()
                .items_center()
                .h(px(48.))
                .rounded_md()
                .px_3()
                .gap_2()
                .when(row == picker.cursor, |s| s.bg(rgb(ui.selected)))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(ui.hover)))
                .on_click(cx.listener(move |tabs, _, w, cx| tabs.choose(i, false, w, cx)))
                .child(
                    div()
                        .id(("mark-session", i))
                        .flex_none()
                        .w(px(21.))
                        .text_size(px(19.))
                        .text_color(rgb(if checked { ui.link } else { ui.muted }))
                        .child(if checked { "☑" } else { "☐" })
                        .tooltip(tip(tr("Toggle selection    Space")))
                        .on_click(cx.listener(move |tabs, _, w, cx| {
                            cx.stop_propagation();
                            tabs.toggle_sessions(Some(i), w, cx);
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
                        .id(("session-name", i))
                        .min_w_0()
                        .flex_1()
                        .line_height(px(19.))
                        .tooltip(tip(format!("{title}  ·  {details}")))
                        .child(
                            div()
                                .truncate()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(title.to_owned()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(ui.muted))
                                .child(details),
                        ),
                )
                .when(draft, |s| {
                    s.child(
                        div()
                            .text_size(px(12.))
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
                            .id(("session-rename", i))
                            .rounded_md()
                            .px_1()
                            .text_color(rgb(ui.muted))
                            .hover(|s| s.text_color(rgb(ui.link)))
                            .tooltip(tip(tr("Rename session    F2")))
                            .child("✎")
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                cx.stop_propagation();
                                tabs.rename_session(i, w, cx);
                            })),
                    )
                    .child(
                        div()
                            .id(("end-session", i))
                            .rounded_md()
                            .px_2()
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
                                tabs.confirm_end(i, w, cx);
                            })),
                    )
                });
            // Each scroll item represents one session, including its optional heading.
            rows = rows.child(
                div()
                    .when(picker.grouped && last != Some(project), |s| {
                        s.child(
                            div()
                                .id(("project", i))
                                .truncate()
                                .text_color(rgb(ui.link))
                                .text_size(px(13.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .pt_2()
                                .tooltip(tip(project.to_owned()))
                                .child(project.to_owned()),
                        )
                    })
                    .child(cell),
            );
            last = Some(project);
        }
        rows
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
        let Some(Panel::Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.panel
        else {
            return;
        };
        let entry = &list.entries[index];
        if picker.composing(cx)
            || !self.can_end(
                self.session_index(route, entry.id, cx),
                entry,
                &list.instance,
                cx,
            )
        {
            return;
        }
        let input = field(msg("Session {}", &[&entry.id]), cx);
        input.update(cx, |field, cx| {
            field.set_text(entry.name.clone().unwrap_or_default(), cx);
            field.edit(TextEdit::SelectAll, w, cx);
        });
        w.focus(&input.read(cx).focus.clone(), cx);
        let subscription = cx.observe(&input, |_, _, cx| cx.notify());
        if let Some(Panel::Sessions { picker, .. }) = &mut self.panel {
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
        if let Some(Panel::Sessions { picker, .. }) = &mut self.panel {
            picker.rename = None;
            w.focus(&self.panel_focus, cx);
            w.set_window_title(tr("GladTerm · Sessions"));
            cx.notify();
        }
    }

    fn save_session_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Sessions {
            route,
            list,
            picker,
            ..
        }) = &self.panel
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
            .session_index(route, id, cx)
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
        let mut panel = self.panel.take().unwrap();
        self.present(Panel::Busy, w, cx);
        cx.spawn_in(w, async move |this, cx| {
            let result = job.await;
            let _ = this.update_in(cx, |tabs, w, cx| {
                let Panel::Sessions { list, picker, .. } = &mut panel else {
                    unreachable!()
                };
                match result {
                    Ok(()) => {
                        list.entries[index].name = updated;
                        picker.rename = None;
                        picker.filter_rows(list);
                        if let Some(pos) = picker.rows.iter().position(|&i| i == index) {
                            picker.cursor = pos;
                            picker.scroll.scroll_to_item(pos);
                        }
                    }
                    Err(reason) => {
                        picker.rename.as_mut().unwrap().error = Some(msg(
                            "Cannot rename this session. Press Esc and refresh with F5. {}",
                            &[&tr(&reason)],
                        ));
                    }
                }
                tabs.finish_pending(Some(panel), w, cx);
                if let Some(Panel::Sessions { picker, .. }) = &tabs.panel
                    && let Some(rename) = &picker.rename
                {
                    w.set_window_title(tr("GladTerm · Rename session"));
                    w.focus(&rename.name.read(cx).focus.clone(), cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn render_session_rename(
        &self,
        r: &Rename,
        list: &wire::SessionList,
        card: Div,
        cx: &Context<Self>,
    ) -> Div {
        let ui = Theme::get(cx).ui();
        let valid = r.valid(cx);
        let button = |key: &'static str| {
            div()
                .id(key)
                .rounded_md()
                .py_1()
                .px_3()
                .bg(rgb(ui.control))
                .hover(|s| s.bg(rgb(ui.hover)))
                .cursor_pointer()
                .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
                .child(tr(key))
        };
        card.child(
            div()
                .flex()
                .gap_3()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(px(20.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(tr("Rename session")),
                )
                .child(msg("Session {}", &[&list.entries[r.index].id]))
                .child(Self::panel_close(cx)),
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
                        .text_size(px(13.))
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
