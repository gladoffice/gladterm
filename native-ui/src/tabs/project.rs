//! An explicit local scope. Searching terminal scrollback never opens an agent log.
use super::{Panel, Tabs, docks::Item};
use crate::{
    chat_view::{Draft, TextEdit},
    history,
    i18n::{msg, tr},
    project_search::{self as files, Options},
    theme::{Theme, ui_text},
    views::Kind,
};
use gpui::{
    App, ClipboardItem, Context, Div, Entity, HighlightStyle, KeyDownEvent, Modifiers, MouseButton,
    Role, ScrollHandle, ScrollStrategy, Stateful, StyledText, Subscription, Task,
    UniformListScrollHandle, Window, div, prelude::*, px, rgb, uniform_list,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const LIMIT: usize = 2000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Names,
    Contents,
    History,
}

enum Row {
    File(files::Hit),
    Message(history::Hit),
}

enum Update {
    Rows(Vec<Row>),
    End(Result<usize, String>),
    Limited,
}

#[derive(Default, Clone, Copy)]
struct Flags {
    case: bool,
    word: bool,
    regex: bool,
    hidden: bool,
    ignored: bool,
    all: bool,
}

struct Job {
    cancel: Arc<AtomicBool>,
    _reader: Task<()>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub(super) struct Search {
    pub(super) input: Entity<Draft>,
    folder: Entity<Draft>,
    glob: Entity<Draft>,
    _subscriptions: Vec<Subscription>,
    scope: Scope,
    flags: Flags,
    related: Option<PathBuf>,
    terms: [String; 3],
    root: PathBuf,
    job: Option<Job>,
    rows: Vec<Row>,
    selected: usize,
    scroll: UniformListScrollHandle,
    status: String,
    detail: Option<gpui::SharedString>,
    detail_scroll: ScrollHandle,
    reading: Option<Task<()>>,
}

impl Search {
    fn composing(&self, cx: &App) -> bool {
        [&self.input, &self.folder, &self.glob]
            .iter()
            .any(|e| e.read(cx).composing())
    }

    fn refresh(
        &mut self,
        force: bool,
        overlays: Option<&Entity<crate::views::Views>>,
        cx: &mut Context<Tabs>,
    ) {
        if self.composing(cx) {
            return;
        }
        let terms = [&self.input, &self.folder, &self.glob].map(|e| e.read(cx).text().to_owned());
        if !force && terms == self.terms {
            return;
        }
        self.terms = terms;
        self.job = None;
        self.reading = None;
        self.detail = None;
        self.selected = 0;
        self.scroll = Default::default();
        self.rows.clear();
        self.status.clear();
        cx.notify();
        let [query, folder, glob] = &self.terms;
        if query.is_empty() && self.related.is_none() {
            return;
        }
        let scope = self.scope;
        let flags = self.flags;
        let related = self.related.clone();
        let query = query.clone();
        self.root = if (folder == "~" || folder.starts_with("~/"))
            && let Some(home) = std::env::home_dir()
        {
            home.join(folder.trim_start_matches('~').trim_start_matches('/'))
        } else {
            PathBuf::from(folder)
        };
        let root = self.root.clone();
        if !root.is_absolute() && !(scope == Scope::History && flags.all) {
            self.status = tr("Enter a local folder path.").into();
            return;
        }
        let glob = glob.clone();
        let documents = overlays
            .filter(|_| scope == Scope::Contents)
            .map(|v| v.read(cx).unsaved_documents(cx))
            .unwrap_or_default();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        self.status = tr("Searching…").into();
        let reader = cx.spawn(async move |this, cx| {
            async_io::Timer::after(Duration::from_millis(130)).await;
            let (send, receive) = async_channel::bounded(4);
            let _scan = cx.background_spawn(async move {
                // Let the first result through immediately, then bound the work per UI update.
                let mut batch = Vec::new();
                let mut count = 0;
                let mut last = Instant::now();
                let mut publish = |row| {
                    count += 1;
                    if count > LIMIT {
                        return false;
                    }
                    batch.push(row);
                    if count == 1
                        || batch.len() >= 64
                        || last.elapsed() >= Duration::from_millis(35)
                    {
                        last = Instant::now();
                        return send
                            .send_blocking(Update::Rows(std::mem::take(&mut batch)))
                            .is_ok();
                    }
                    true
                };
                let result = if scope == Scope::History {
                    let emit = |hit| publish(Row::Message(hit));
                    let report = if let Some(path) = related {
                        history::related_file(&path, &stopped, emit)
                    } else {
                        history::search(
                            &query,
                            (!flags.all).then_some(root.as_path()),
                            &stopped,
                            emit,
                        )
                    };
                    Ok(report.skipped)
                } else {
                    let options = Options {
                        root,
                        query,
                        contents: scope == Scope::Contents,
                        case_sensitive: flags.case,
                        whole_word: flags.word,
                        regex: flags.regex,
                        hidden: flags.hidden,
                        ignored: flags.ignored,
                        glob,
                    };
                    files::search(options, documents, &stopped, |hit| publish(Row::File(hit)))
                        .map(|s| s.skipped)
                };
                if !batch.is_empty() {
                    let _ = send.send_blocking(Update::Rows(batch));
                }
                let _ = send.send_blocking(if count > LIMIT {
                    Update::Limited
                } else {
                    Update::End(result)
                });
            });
            while let Ok(update) = receive.recv().await {
                if this
                    .update(cx, |tabs, cx| {
                        let Some(Panel::Project(panel)) = &mut tabs.panel else {
                            return;
                        };
                        match update {
                            Update::Rows(mut rows) => panel.rows.append(&mut rows),
                            Update::Limited => {
                                panel.status = msg(
                                    "Showing the first {} matches. Refine your search.",
                                    &[&LIMIT],
                                )
                            }
                            Update::End(Ok(skipped)) => {
                                panel.status = if skipped > 0 {
                                    msg("{} matches · {} skipped", &[&panel.rows.len(), &skipped])
                                } else if panel.rows.is_empty() {
                                    tr("No matches").into()
                                } else {
                                    String::new()
                                }
                            }
                            Update::End(Err(error)) => panel.status = error,
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.job = Some(Job {
            cancel,
            _reader: reader,
        });
    }

    fn back(&mut self, w: &mut Window, cx: &mut Context<Tabs>) {
        self.detail = None;
        self.reading = None;
        if self.related.is_none() {
            w.focus(&self.input.read(cx).focus.clone(), cx);
        }
        cx.notify();
    }

    fn copy(&self, cx: &mut Context<Tabs>) {
        let text = if let Some(detail) = &self.detail {
            detail.to_string()
        } else {
            match self.rows.get(self.selected) {
                Some(Row::File(hit)) => hit.path.display().to_string(),
                Some(Row::Message(hit)) => hit.preview.clone(),
                None => return,
            }
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

impl Tabs {
    pub(super) fn open_project(
        &mut self,
        related: Option<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self
            .docks
            .views
            .as_ref()
            .map(|v| v.read(cx).root().to_owned())
            .filter(|root| root.parent().is_some())
            .unwrap_or_else(|| self.docks.project.clone());
        let folder = cx.new(|cx| {
            let mut field = Draft::field(tr("Folder path"), tr("Enter a local folder path."), cx);
            field.set_text(root.display().to_string(), cx);
            field
        });
        let input = cx.new(|cx| {
            Draft::field(
                tr("Search"),
                tr("Search local files and AI conversations."),
                cx,
            )
        });
        let glob = cx.new(|cx| Draft::field(tr("File pattern"), tr("File pattern"), cx));
        let subscriptions = [&input, &folder, &glob].map(|field| {
            cx.observe(field, |tabs, _, cx| {
                if let Some(Panel::Project(p)) = &mut tabs.panel {
                    p.refresh(false, tabs.docks.views.as_ref(), cx);
                }
            })
        });
        let focus = input.read(cx).focus.clone();
        let anchored = related.is_some();
        let mut p = Box::new(Search {
            input,
            folder,
            glob,
            related,
            root,
            _subscriptions: subscriptions.into(),
            scope: if anchored {
                Scope::History
            } else {
                Scope::Contents
            },
            flags: Default::default(),
            terms: Default::default(),
            job: None,
            selected: 0,
            scroll: Default::default(),
            rows: Vec::new(),
            status: String::new(),
            detail: None,
            detail_scroll: ScrollHandle::new(),
            reading: None,
        });
        p.refresh(true, self.docks.views.as_ref(), cx);
        self.present(Panel::Project(p), w, cx);
        if !anchored {
            w.focus(&focus, cx);
        }
    }

    fn project_option(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Panel::Project(p)) = &mut self.panel else {
            return false;
        };
        if p.composing(cx) {
            return false;
        }
        match key {
            "1" | "2" | "3" => {
                p.related = None;
                p.scope = match key {
                    "1" => Scope::Names,
                    "2" => Scope::Contents,
                    _ => Scope::History,
                };
            }
            "a" if p.scope == Scope::History => p.flags.all ^= true,
            "c" if p.scope != Scope::History => p.flags.case ^= true,
            "r" if p.scope != Scope::History => p.flags.regex ^= true,
            "w" if p.scope != Scope::History => p.flags.word ^= true,
            "h" if p.scope != Scope::History => p.flags.hidden ^= true,
            "i" if p.scope != Scope::History => p.flags.ignored ^= true,
            _ => return false,
        }
        p.refresh(true, self.docks.views.as_ref(), cx);
        w.focus(&p.input.read(cx).focus.clone(), cx);
        true
    }

    fn open_result(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Project(p)) = &mut self.panel else {
            return;
        };
        if p.composing(cx) {
            return;
        }
        let Some(row) = p.rows.get(index) else {
            return;
        };
        p.selected = index;
        match row {
            Row::File(hit) => {
                let root = p.root.clone();
                let hit = hit.clone();
                self.show(w, cx);
                let views = self.ensure_views(w, cx);
                if hit.directory {
                    self.open_tool(Item::Builtin(Kind::Files), w, cx);
                    views.update(cx, |v, cx| v.navigate(hit.path, cx));
                } else {
                    views.update(cx, |v, cx| {
                        v.open_location(root, hit.path, hit.line, hit.column, cx)
                    });
                }
            }
            Row::Message(hit) => {
                let hit = hit.clone();
                p.detail_scroll = ScrollHandle::new();
                let load = cx.background_spawn(async move { history::read_message(&hit) });
                p.reading = Some(cx.spawn_in(w, async move |this, cx| {
                    let message = load.await;
                    let _ = this.update_in(cx, |tabs, w, cx| {
                        if let Some(Panel::Project(p)) = &mut tabs.panel {
                            p.reading = None;
                            match message {
                                Ok(text) => {
                                    p.detail = Some(text.into());
                                    w.focus(&tabs.panel_focus, cx);
                                }
                                Err(_) => {
                                    p.back(w, cx);
                                    p.status = tr("Conversation changed. Search again to read the latest message.").into();
                                }
                            }
                            cx.notify();
                        }
                    });
                }));
                cx.notify();
            }
        }
    }

    pub(super) fn project_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Project(p)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || e.prefer_character_input || p.composing(cx) {
            return;
        }
        let k = &e.keystroke;
        let m = k.modifiers;
        let key = k.key.as_str();
        if m == Modifiers::alt() {
            if !e.is_held && self.project_option(key, w, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if m == Modifiers::control() | Modifiers::shift() && key == "c" {
            p.copy(cx);
        } else if m == Modifiers::control()
            && key == "l"
            && p.detail.is_none()
            && p.related.is_none()
            && !(p.scope == Scope::History && p.flags.all)
        {
            w.focus(&p.folder.read(cx).focus.clone(), cx);
            p.folder
                .update(cx, |d, cx| d.edit(TextEdit::SelectAll, w, cx));
        } else if m == Modifiers::default() {
            match key {
                "escape" if p.detail.is_some() || p.reading.is_some() => p.back(w, cx),
                "escape" => self.show(w, cx),
                "f5" if !e.is_held => {
                    p.back(w, cx);
                    p.refresh(true, self.docks.views.as_ref(), cx);
                }
                "tab" if p.detail.is_none() && p.related.is_none() => {
                    let field = if p.folder.read(cx).focus.is_focused(w) {
                        &p.input
                    } else if p.scope != Scope::History && p.input.read(cx).focus.is_focused(w) {
                        &p.glob
                    } else if p.scope == Scope::History && p.flags.all {
                        &p.input
                    } else {
                        &p.folder
                    };
                    w.focus(&field.read(cx).focus.clone(), cx);
                }
                "pageup" | "pagedown" | "home" | "end" if p.detail.is_some() => {
                    let scroll = &p.detail_scroll;
                    let page = scroll.bounds().size.height;
                    let mut offset = scroll.offset();
                    offset.y = match key {
                        "pageup" => offset.y + page,
                        "pagedown" => offset.y - page,
                        "home" => px(0.),
                        _ => -scroll.max_offset().y,
                    }
                    .clamp(-scroll.max_offset().y, px(0.));
                    scroll.set_offset(offset);
                }
                "up" | "down" if !p.rows.is_empty() => {
                    p.reading = None;
                    let n = p.rows.len();
                    let index = (p.selected + if key == "up" { n - 1 } else { 1 }) % n;
                    p.selected = index;
                    p.scroll.scroll_to_item(index, ScrollStrategy::Center);
                    if p.detail.is_some() {
                        self.open_result(index, w, cx);
                    }
                }
                "enter" if !e.is_held && p.folder.read(cx).focus.is_focused(w) => {
                    w.focus(&p.input.read(cx).focus.clone(), cx)
                }
                "enter" if !e.is_held => {
                    let index = p.selected;
                    self.open_result(index, w, cx);
                }
                _ => return,
            }
        } else {
            return;
        }
        cx.notify();
        cx.stop_propagation();
    }
}

impl Search {
    fn option(
        &self,
        key: &'static str,
        label: &'static str,
        selected: bool,
        icon: Option<Div>,
        cx: &Context<Tabs>,
    ) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let text = tr(label);
        let mut button = div()
            .id(label)
            .role(Role::Button)
            .aria_label(text)
            .aria_toggled(selected.into())
            .flex()
            .min_w_0()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(if selected { ui.selected } else { ui.control }))
            .text_color(rgb(if selected { ui.link } else { ui.muted }))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
            .tooltip(super::tip(format!("{text}    Alt+{}", key.to_uppercase())))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |tabs, _, w, cx| {
                tabs.project_option(key, w, cx);
            }));
        if let Some(icon) = icon {
            button = button.child(icon);
        }
        if key.as_bytes()[0].is_ascii_digit() || key == "a" {
            button = button.child(div().truncate().child(text));
        }
        button
    }

    fn result(&self, index: usize, cx: &Context<Tabs>) -> Stateful<Div> {
        let ui = Theme::get(cx).ui();
        let (icon, label, title, text, span) = match &self.rows[index] {
            Row::File(hit) => {
                let icon = if hit.directory {
                    crate::icon!("folder", 17.)
                } else {
                    crate::icon!("file-text", 17.)
                };
                let relative = hit.path.strip_prefix(&self.root).unwrap_or(&hit.path);
                (
                    icon,
                    hit.line
                        .map(|line| format!("{}:{line}", relative.display()))
                        .unwrap_or_default(),
                    hit.path.display().to_string(),
                    &hit.text,
                    Some(hit.matched.clone()),
                )
            }
            Row::Message(hit) => {
                let who = tr(match hit.role {
                    history::Role::User => "User",
                    history::Role::Assistant => "Assistant",
                });
                let cwd = hit
                    .cwd
                    .as_deref()
                    .map_or_else(String::new, |path| path.display().to_string());
                let date = hit
                    .timestamp
                    .split_once('T')
                    .map_or(hit.timestamp.as_str(), |(date, _)| date);
                (
                    crate::icon!("bot", 17.),
                    format!("{} · {who}   {date}", hit.agent),
                    format!("{cwd}\n{}\n{}", hit.timestamp, hit.session),
                    &hit.preview,
                    hit.matched.clone(),
                )
            }
        };
        let highlights = span.filter(|span| !span.is_empty()).map(|range| {
            (
                range,
                HighlightStyle {
                    color: Some(rgb(ui.on_accent).into()),
                    background_color: Some(rgb(ui.accent).into()),
                    ..Default::default()
                },
            )
        });
        let line_height = ui_text(cx) + px(6.);
        div()
            .id(("project-match", index))
            .role(Role::ListBoxOption)
            .aria_label(text.clone())
            .aria_selected(self.selected == index)
            .h(if self.scope == Scope::Names {
                line_height + px(14.)
            } else {
                line_height * 2. + px(14.)
            })
            .w_full()
            .flex()
            .gap_3()
            .items_center()
            .px_3()
            .rounded_md()
            .cursor_pointer()
            .when(self.selected == index, |s| s.bg(rgb(ui.selected)))
            .hover(|s| s.bg(rgb(ui.hover)))
            .tooltip(super::tip(title))
            .child(icon.text_color(rgb(ui.link)))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .line_height(line_height)
                    .when(!label.is_empty(), |s| {
                        s.child(div().truncate().text_color(rgb(ui.link)).child(label))
                    })
                    .child(
                        div()
                            .truncate()
                            .child(StyledText::new(text.clone()).with_highlights(highlights)),
                    ),
            )
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |tabs, _, w, cx| tabs.open_result(index, w, cx)))
    }

    pub(super) fn render(&self, tabs: &Tabs, card: Div, cx: &Context<Tabs>) -> Div {
        let ui = Theme::get(cx).ui();
        let card = card
            .max_w(px(930.))
            .h_full()
            .gap_2()
            .child(tabs.search_header(
                gladterm_control::Action::ProjectSearch,
                self.rows.len().to_string(),
                cx,
            ));
        if let Some(text) = &self.detail {
            return card
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(super::picker::button(ui, "Back").on_click(cx.listener(
                            |tabs, _, w, cx| {
                                if let Some(Panel::Project(p)) = &mut tabs.panel {
                                    p.back(w, cx);
                                }
                            },
                        )))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_color(rgb(ui.muted))
                                .child(tr("Read only")),
                        )
                        .child(super::picker::button(ui, "Copy").on_click(cx.listener(
                            |tabs, _, _, cx| {
                                if let Some(Panel::Project(p)) = &tabs.panel {
                                    p.copy(cx);
                                }
                            },
                        ))),
                )
                .child(
                    div()
                        .id("conversation-message")
                        .flex_1()
                        .min_h_0()
                        .pr_3()
                        .overflow_y_scroll()
                        .track_scroll(&self.detail_scroll)
                        .child(text.clone()),
                )
                .children(crate::scrollbar::vertical(&self.detail_scroll, cx));
        }
        let history = self.scope == Scope::History;
        let mut scopes = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(self.option(
                "1",
                "File names",
                self.scope == Scope::Names,
                Some(crate::icon!("folder", 16.)),
                cx,
            ))
            .child(self.option(
                "2",
                "File contents",
                self.scope == Scope::Contents,
                Some(crate::icon!("file-text", 16.)),
                cx,
            ))
            .child(self.option(
                "3",
                "AI conversations",
                history,
                Some(crate::icon!("bot", 16.)),
                cx,
            ));
        if history && self.related.is_none() {
            scopes = scopes.child(div().flex_1()).child(self.option(
                "a",
                "Search all projects",
                self.flags.all,
                Some(crate::icons::checkbox(self.flags.all, ui)),
                cx,
            ));
        }
        let mut card = card.child(scopes);
        if let Some(path) = &self.related {
            card = card.child(div().truncate().text_color(rgb(ui.link)).child(format!(
                "{} · {}",
                tr("Related conversations"),
                path.display()
            )));
        } else {
            let mut query = div()
                .flex()
                .items_center()
                .flex_none()
                .gap_1()
                .child(div().min_w_0().flex_1().child(self.input.clone()));
            if !history {
                query = query
                    .child(self.option(
                        "c",
                        "Match case",
                        self.flags.case,
                        Some(crate::icon!("case-sensitive", 17.)),
                        cx,
                    ))
                    .child(self.option(
                        "w",
                        "Whole word",
                        self.flags.word,
                        Some(crate::icon!("whole-word", 17.)),
                        cx,
                    ))
                    .child(self.option(
                        "r",
                        "Regex",
                        self.flags.regex,
                        Some(crate::icon!("regex", 17.)),
                        cx,
                    ));
            }
            card = card.child(query);
            if !history || !self.flags.all {
                let mut filters = div()
                    .flex()
                    .flex_none()
                    .gap_1()
                    .items_center()
                    .child(crate::icon!("folder-open", 16.).text_color(rgb(ui.muted)))
                    .child(div().flex_1().min_w_0().child(self.folder.clone()));
                if !history {
                    filters = filters
                        .child(div().w(px(144.)).min_w_0().child(self.glob.clone()))
                        .child(self.option(
                            "h",
                            "Include hidden files",
                            self.flags.hidden,
                            Some(crate::icon!("eye", 17.)),
                            cx,
                        ))
                        .child(self.option(
                            "i",
                            "Include ignored files",
                            self.flags.ignored,
                            Some(crate::icon!("list-collapse", 17.)),
                            cx,
                        ));
                }
                card = card.child(filters);
            }
            if history && self.terms[0].is_empty() {
                card = card.child(div().text_color(rgb(ui.muted)).child(tr("Search visible messages in local Claude Code and Codex history. No index is saved.")));
            }
        }
        let results = uniform_list(
            "project-results",
            self.rows.len(),
            cx.processor(|tabs, range: std::ops::Range<usize>, _, cx| {
                let Some(Panel::Project(p)) = &tabs.panel else {
                    return Vec::new();
                };
                range.map(|index| p.result(index, cx)).collect::<Vec<_>>()
            }),
        );
        let footer = if self.status.is_empty() {
            tr("Up/Down   Select     Enter   Jump     Ctrl Shift C   Copy     F5   Refresh     Esc   Back").to_owned()
        } else {
            self.status.clone()
        };
        card.child(results.track_scroll(&self.scroll).min_h_0().flex_1())
            .children(crate::scrollbar::vertical(&self.scroll, cx))
            .child(div().text_color(rgb(ui.muted)).truncate().child(footer))
    }
}
