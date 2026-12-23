//! An explicit local scope. Searching terminal scrollback never opens an agent log.
mod location;
use super::{Panel, Tabs};
use crate::{
    chat_view::{Draft, TextEdit},
    file_index, history,
    i18n::{msg, tr},
    project_search::{
        self as files, Options,
        replace::{Batch, Replacement},
    },
    theme::{Theme, ui_text},
    views::{Kind, editor_views},
};
use gladterm_control::Action as Cmd;
use gpui::{
    App, ClipboardItem, Context, Div, Entity, HighlightStyle, KeyDownEvent, Modifiers, MouseButton,
    Role, ScrollHandle, ScrollStrategy, Stateful, StyledText, Subscription, Task,
    UniformListScrollHandle, Window, div, prelude::*, px, rgb, uniform_list,
};
use std::{
    collections::HashSet,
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
    End(Result<(usize, bool), String>),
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
    indexed: bool,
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
    location: location::Location,
    glob: Entity<Draft>,
    replacement: Entity<Draft>,
    replace: bool,
    review: Option<Review>,
    complete: bool,
    confirm_index: bool,
    indexing: Option<Job>,
    index_status: String,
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

struct Review {
    batch: Batch,
    saved: bool,
    saving: Option<Task<()>>,
    scroll: UniformListScrollHandle,
}

fn dirty_paths(cx: &App) -> HashSet<PathBuf> {
    let mut dirty = HashSet::new();
    for views in editor_views(cx) {
        dirty.extend(
            views
                .read(cx)
                .dirty_documents(cx)
                .map(|(path, _)| path.to_owned()),
        );
    }
    dirty
}

impl Search {
    pub(super) fn action(&self) -> Cmd {
        if self.scope == Scope::History {
            Cmd::HistorySearch
        } else {
            Cmd::FileSearch
        }
    }

    pub(super) fn title(&self) -> &'static str {
        if self.scope == Scope::History {
            "GladTerm · AI conversations"
        } else {
            "GladTerm · File"
        }
    }

    pub(super) fn can_switch(&self) -> bool {
        !self.confirm_index && self.review.is_none()
    }

    fn answer_index(&mut self, confirm: bool, w: &mut Window, cx: &mut Context<Tabs>) {
        self.confirm_index = false;
        w.focus(&self.input.read(cx).focus.clone(), cx);
        if confirm {
            self.index(true, cx);
        }
        cx.notify();
    }

    fn reset_index(&mut self) {
        self.indexing = None;
        self.flags.indexed = false;
        self.index_status.clear();
    }

    fn index(&mut self, build: bool, cx: &mut Context<Tabs>) {
        if self.indexing.is_some() {
            return;
        }
        let root = self.root.clone();
        let contents = self.scope == Scope::Contents;
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let work = cx.background_spawn(async move {
            use file_index::manager::{self, Action};
            let action = if build {
                Action::Build(root.clone(), contents)
            } else {
                Action::Delete(root.clone(), contents)
            };
            manager::apply(action, &stopped).map(|catalog| {
                let root = root.canonicalize().unwrap_or(root);
                catalog
                    .entries
                    .into_iter()
                    .find(|entry| entry.root == root && entry.contents == contents)
                    .map(|entry| entry.stats)
            })
        });
        self.index_status = tr("Loading…").into();
        self.indexing = Some(Job {
            cancel,
            _reader: cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |tabs, cx| {
                    let Some(Panel::Project(p)) = &mut tabs.panel else {
                        return;
                    };
                    p.indexing = None;
                    match result {
                        Ok(stats) => {
                            p.flags.indexed = stats.is_some();
                            p.index_status = match stats {
                                Some(stats) => msg(
                                    "{} entries · {} skipped",
                                    &[&stats.entries, &stats.skipped],
                                ),
                                None => tr("Live").into(),
                            };
                            p.refresh(true, cx);
                        }
                        Err(error) => {
                            p.index_status = format!(
                                "{} {error}",
                                tr("Check your state directory permissions and available space.")
                            );
                        }
                    }
                    cx.notify();
                });
            }),
        });
        cx.notify();
    }

    fn preview(&mut self, w: &mut Window, cx: &mut Context<Tabs>) {
        if self.flags.all
            || !self.replace
            || !self.complete
            || self.rows.is_empty()
            || self.composing(cx)
        {
            return;
        }
        let pattern = match files::pattern(
            &self.terms[0],
            self.flags.case,
            self.flags.word,
            self.flags.regex,
        ) {
            Ok(pattern) => pattern,
            Err(error) => {
                self.status = error.to_string();
                cx.notify();
                return;
            }
        };
        let request = Replacement {
            pattern,
            captures: self.flags.regex,
            value: self.replacement.read(cx).text().to_owned(),
        };
        let root = self.root.clone();
        let hits = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::File(hit) => Some(hit.clone()),
                Row::Message(_) => None,
            })
            .collect();
        let dirty = dirty_paths(cx);
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let work = cx.background_spawn(async move {
            let result = request.preview(&root, hits, dirty, &stopped);
            (request.value, result)
        });
        self.job = Some(Job {
            cancel,
            _reader: cx.spawn_in(w, async move |this, cx| {
                let (value, result) = work.await;
                let _ = this.update_in(cx, |tabs, w, cx| {
                    let Some(Panel::Project(panel)) = &mut tabs.panel else {
                        return;
                    };
                    panel.complete = true;
                    if !panel.replace || value != panel.replacement.read(cx).text() {
                        panel.status.clear();
                        cx.notify();
                        return;
                    }
                    match result {
                        Err(error) => panel.status = error,
                        Ok(batch) if batch.changes.is_empty() => {
                            panel.status = tr("No changes").into()
                        }
                        Ok(batch) => {
                            panel.review = Some(Review {
                                batch,
                                saved: false,
                                saving: None,
                                scroll: Default::default(),
                            });
                            panel.status.clear();
                            w.focus(&tabs.panel_focus, cx);
                        }
                    }
                    cx.notify();
                });
            }),
        });
        self.complete = false;
        self.status = tr("Loading…").into();
        cx.notify();
    }

    fn leave_review(&mut self, w: &mut Window, cx: &mut Context<Tabs>) {
        if self.review.as_ref().is_some_and(|r| r.saving.is_some()) {
            return;
        }
        if self.review.take().is_some_and(|review| review.saved) {
            self.refresh(true, cx);
        }
        w.focus(&self.replacement.read(cx).focus.clone(), cx);
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Tabs>) {
        let Some(review) = &mut self.review else {
            return;
        };
        if review.batch.edits.is_empty() || review.saving.is_some() {
            return;
        }
        let undo = review.saved;
        let edits = std::mem::take(&mut review.batch.edits);
        let root = Arc::new(self.root.clone());
        let mut report = Batch::default();
        for change in &review.batch.changes {
            if change.line.is_none() && !change.before.is_empty() {
                report.skip(change.path.clone(), change.before.clone());
            }
        }
        review.saving = Some(cx.spawn(async move |this, cx| {
            for edit in edits {
                let Ok(dirty) = this.update(cx, |_, cx| dirty_paths(cx)) else {
                    return;
                };
                let root = root.clone();
                let path = edit.path.clone();
                match cx
                    .background_spawn(async move { edit.save(&root, &dirty) })
                    .await
                {
                    Ok(reverse) => report.accepted(reverse, undo),
                    Err(error) => report.skip(path, error),
                }
            }
            let _ = this.update(cx, |tabs, cx| {
                let Some(Panel::Project(panel)) = &mut tabs.panel else {
                    return;
                };
                panel.review = Some(Review {
                    batch: report,
                    saved: true,
                    saving: None,
                    scroll: Default::default(),
                });
                for editor in editor_views(cx) {
                    editor.update(cx, |v, cx| v.check_document_change(cx));
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Review {
    fn render(&self, root: &std::path::Path, card: Div, cx: &Context<Tabs>) -> Div {
        use super::picker::button;
        let ui = Theme::get(cx).ui();
        let status = if self.saving.is_some() {
            tr("Saving…").to_owned()
        } else if self.saved {
            msg(
                "{} files saved · {} skipped",
                &[
                    &(self.batch.changes.len() - self.batch.skipped),
                    &self.batch.skipped,
                ],
            )
        } else {
            msg(
                "{} replacements in {} files · {} skipped",
                &[
                    &self.batch.replacements,
                    &self.batch.edits.len(),
                    &self.batch.skipped,
                ],
            )
        };
        let mut header = div().flex().flex_none().items_center().gap_2().child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_color(rgb(ui.link))
                .child(status),
        );
        if self.saving.is_none() {
            header = header.child(
                button(ui, if self.saved { "Back" } else { "Cancel" }).on_click(cx.listener(
                    |tabs, _, w, cx| {
                        if let Some(Panel::Project(p)) = &mut tabs.panel {
                            p.leave_review(w, cx);
                        }
                    },
                )),
            );
            if !self.batch.edits.is_empty() {
                let label = if self.saved { "Undo" } else { "Replace all" };
                header = header.child(
                    button(ui, label)
                        .bg(rgb(ui.accent))
                        .text_color(rgb(ui.on_accent))
                        .hover(|s| s.bg(rgb(ui.accent_hover)))
                        .tooltip(super::tip(format!(
                            "{}    {}",
                            tr(label),
                            if self.saved {
                                "Ctrl+Z"
                            } else {
                                "Ctrl+Shift+Enter"
                            }
                        )))
                        .on_click(cx.listener(|tabs, _, _, cx| {
                            if let Some(Panel::Project(p)) = &mut tabs.panel {
                                p.apply(cx);
                            }
                        })),
                );
            }
        }
        let list = uniform_list(
            "review-changes",
            self.batch.changes.len(),
            cx.processor(move |tabs, range: std::ops::Range<usize>, _, cx| {
                let Some(Panel::Project(panel)) = &tabs.panel else {
                    return Vec::new();
                };
                let Some(review) = &panel.review else {
                    return Vec::new();
                };
                let height = ui_text(cx) + px(6.);
                range
                    .map(|index| {
                        let row = &review.batch.changes[index];
                        let path = row
                            .path
                            .strip_prefix(&panel.root)
                            .unwrap_or(&row.path)
                            .display()
                            .to_string();
                        let label = row
                            .line
                            .map_or_else(|| path.clone(), |n| format!("{path}:{n}"));
                        let mut item = div()
                            .id(("edit-preview", index))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .w_full()
                            .px_2()
                            .line_height(height)
                            .h(height * if review.saved { 2. } else { 3. } + px(8.))
                            .hover(|s| s.bg(rgb(ui.hover)))
                            .tooltip(super::tip(row.path.display().to_string()))
                            .child(div().truncate().text_color(rgb(ui.link)).child(label));
                        if row.line.is_some() || !row.before.is_empty() {
                            item = item.child(
                                div()
                                    .truncate()
                                    .text_color(rgb(ui.error))
                                    .child(row.before.clone()),
                            );
                        } else {
                            item = item.child(crate::icon!("check", 16.).text_color(rgb(ui.link)));
                        }
                        if row.line.is_some() {
                            item = item.child(
                                div()
                                    .truncate()
                                    .text_color(rgb(ui.text))
                                    .child(row.after.clone()),
                            );
                        }
                        item
                    })
                    .collect::<Vec<_>>()
            }),
        );
        card.child(header)
            .child(
                div()
                    .truncate()
                    .text_color(rgb(ui.muted))
                    .child(root.display().to_string()),
            )
            .when(!self.saved, |s| {
                s.child(div().text_color(rgb(ui.warning)).child(tr(
                    "Review changes before saving. Only the files shown here will be edited.",
                )))
            })
            .child(list.track_scroll(&self.scroll).min_h_0().flex_1())
            .children(crate::scrollbar::vertical(&self.scroll, cx))
    }
}

impl Search {
    fn composing(&self, cx: &App) -> bool {
        [&self.input, &self.folder, &self.glob, &self.replacement]
            .iter()
            .any(|e| e.read(cx).composing())
    }

    fn refresh(&mut self, force: bool, cx: &mut Context<Tabs>) {
        if self.composing(cx) {
            return;
        }
        let terms = [&self.input, &self.folder, &self.glob].map(|e| e.read(cx).text().to_owned());
        if !force && terms == self.terms {
            return;
        }
        if self.review.is_some() || self.confirm_index {
            return;
        }
        if self.terms[1] != terms[1] {
            self.location.edited(&terms[1]);
            self.reset_index();
        }
        self.complete = false;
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
        let scope = self.scope;
        let flags = self.flags;
        let include_names = scope == Scope::Contents && !self.replace;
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
        if !root.is_absolute() && !flags.all {
            self.status = tr("Enter a local folder path.").into();
            return;
        }
        if query.is_empty() && self.related.is_none() {
            return;
        }
        if self.indexing.is_none() {
            self.index_status.clear();
        }
        let glob = glob.clone();
        let mut documents = std::collections::HashMap::new();
        if scope == Scope::Contents {
            for views in editor_views(cx) {
                documents.extend(views.read(cx).unsaved_documents(cx));
            }
        }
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
                    Ok((report.skipped,false))
                } else {
                    let options = Options {
                        root,
                        query,
                        contents: scope == Scope::Contents,
                        include_names,
                        indexed: flags.indexed || flags.all,
                        all_indexed: flags.all,
                        case_sensitive: flags.case,
                        whole_word: flags.word,
                        regex: flags.regex,
                        hidden: flags.hidden,
                        ignored: flags.ignored,
                        glob,
                    };
                    files::search(options, documents, &stopped, |hit| publish(Row::File(hit)))
                        .map(|s| (s.skipped,s.indexed))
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
                            Update::End(Ok((skipped, indexed))) => {
                                panel.complete = true;
                                if panel.scope != Scope::History && panel.indexing.is_none() {
                                    panel.index_status = match (indexed, panel.scope) {
                                        (true, Scope::Names) => tr("Indexed results may be out of date. Rebuild the index to refresh."),
                                        (true, _) => tr("Indexed"),
                                        _ => tr("Live"),
                                    }.into();
                                }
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
        mode: Cmd,
        related: Option<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scope = if mode == Cmd::HistorySearch {
            Scope::History
        } else {
            Scope::Contents
        };
        if let Some(Panel::Project(panel)) = &mut self.panel
            && related.is_none()
        {
            if panel.composing(cx) || !panel.can_switch() {
                return;
            }
            panel.scope = scope;
            panel.related = None;
            panel.flags = Flags::default();
            panel.replace = false;
            panel.reset_index();
            panel.refresh(true, cx);
            w.set_window_title(tr(panel.title()));
            w.focus(&panel.input.read(cx).focus.clone(), cx);
            cx.notify();
            return;
        }
        let root = self.project_root(cx);
        let folder = cx.new(|cx| {
            let mut field = Draft::field(tr("Folder path"), tr("Enter a local folder path."), cx);
            field.set_text(root.display().to_string(), cx);
            field
        });
        let input = cx.new(|cx| Draft::field(tr("Search"), tr("Search"), cx));
        let glob = cx.new(|cx| Draft::field(tr("File pattern"), tr("File pattern"), cx));
        let subscriptions = [&input, &folder, &glob].map(|field| {
            cx.observe(field, |tabs, _, cx| {
                if let Some(Panel::Project(p)) = &mut tabs.panel {
                    p.refresh(false, cx);
                }
            })
        });
        let focus = input.read(cx).focus.clone();
        let anchored = related.is_some();
        let mut p = Box::new(Search {
            input,
            folder,
            location: Default::default(),
            glob,
            replacement: cx.new(|cx| {
                let mut field = Draft::field(tr("Replace"), tr("Replace"), cx);
                field.keep_breaks = true;
                field
            }),
            replace: false,
            review: None,
            complete: false,
            confirm_index: false,
            indexing: None,
            index_status: String::new(),
            related,
            root,
            _subscriptions: subscriptions.into(),
            scope,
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
        p.refresh(true, cx);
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
            "1" if p.scope != Scope::History && p.indexing.is_none() => {
                p.replace = false;
                p.scope = if p.scope == Scope::Contents {
                    Scope::Names
                } else {
                    Scope::Contents
                };
            }
            "e" if p.scope == Scope::Contents && !p.flags.all => {
                p.replace ^= true;
                p.refresh(true, cx);
                let target = if p.replace { &p.replacement } else { &p.input };
                w.focus(&target.read(cx).focus.clone(), cx);
                cx.notify();
                return true;
            }
            "x" if p.scope != Scope::History && !p.flags.all => {
                p.flags.indexed ^= true;
                if p.indexing.is_none() {
                    p.index_status.clear();
                }
            }
            "b" | "d" if !p.flags.all && p.scope != Scope::History && p.root.is_absolute() => {
                if p.indexing.is_none() && key == "b" && p.scope == Scope::Contents {
                    p.confirm_index = true;
                    w.focus(&self.panel_focus, cx);
                    cx.notify();
                } else {
                    p.index(key == "b", cx);
                }
                return true;
            }
            "a" if p.related.is_none() && p.indexing.is_none() => {
                p.flags.all ^= true;
                p.replace = false;
            }
            "c" if p.scope != Scope::History => p.flags.case ^= true,
            "r" if p.scope != Scope::History => p.flags.regex ^= true,
            "w" if p.scope != Scope::History => p.flags.word ^= true,
            "h" if p.scope != Scope::History => p.flags.hidden ^= true,
            "i" if p.scope != Scope::History => p.flags.ignored ^= true,
            _ => return false,
        }
        p.refresh(true, cx);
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
                let root = if p.flags.all {
                    hit.path.parent().unwrap().to_path_buf()
                } else {
                    p.root.clone()
                };
                let hit = hit.clone();
                self.show(w, cx);
                if hit.directory {
                    let views = self.ensure_views(Kind::Files, w, cx);
                    self.open_tool(self.builtin(Kind::Files), w, cx);
                    views.update(cx, |v, cx| v.navigate(hit.path, cx));
                } else {
                    let views = self.ensure_views(Kind::Editor, w, cx);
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
        if w.is_window_active() && !e.prefer_character_input && self.location_key(e, w, cx) {
            cx.stop_propagation();
            return;
        }
        let Some(Panel::Project(p)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || e.prefer_character_input || p.composing(cx) {
            return;
        }
        let k = &e.keystroke;
        let m = k.modifiers;
        let key = k.key.as_str();
        if p.confirm_index {
            if !e.is_held && m == Modifiers::default() && matches!(key, "y" | "escape") {
                p.answer_index(key == "y", w, cx);
            }
            cx.stop_propagation();
            return;
        }
        if let Some(review) = &p.review {
            let confirm = if review.saved {
                m == Modifiers::secondary_key(cx) && key == "z"
            } else {
                m == Modifiers::secondary_key(cx) | Modifiers::shift() && key == "enter"
            };
            if m == Modifiers::secondary_key(cx) | Modifiers::shift() && key == "c" {
                let mut text = String::new();
                for change in &review.batch.changes {
                    use std::fmt::Write;
                    let path = change.path.display();
                    if let Some(line) = change.line {
                        let _ = writeln!(
                            text,
                            "{path}:{line}\n- {}\n+ {}",
                            change.before, change.after
                        );
                    } else {
                        let _ = writeln!(text, "{path} {}", change.before);
                    }
                }
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            } else if !e.is_held && key == "escape" {
                p.leave_review(w, cx);
            } else if confirm && !e.is_held {
                p.apply(cx);
            }
            cx.stop_propagation();
            return;
        }
        if p.scope == Scope::Contents
            && p.replace
            && m == Modifiers::secondary_key(cx)
            && key == "enter"
        {
            if !e.is_held {
                p.preview(w, cx);
            }
            cx.stop_propagation();
            return;
        }
        if m == Modifiers::alt() {
            if !e.is_held && self.project_option(key, w, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if m == Modifiers::secondary_key(cx) | Modifiers::shift() && key == "c" {
            p.copy(cx);
        } else if m == Modifiers::secondary_key(cx)
            && key == "l"
            && p.detail.is_none()
            && p.related.is_none()
            && !p.flags.all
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
                    p.refresh(true, cx);
                }
                "tab" if p.detail.is_none() && p.related.is_none() => {
                    let field = if p.folder.read(cx).focus.is_focused(w) {
                        &p.input
                    } else if p.scope == Scope::Contents
                        && p.replace
                        && p.input.read(cx).focus.is_focused(w)
                    {
                        &p.replacement
                    } else if p.scope != Scope::History
                        && (p.input.read(cx).focus.is_focused(w)
                            || p.replacement.read(cx).focus.is_focused(w))
                    {
                        &p.glob
                    } else if p.flags.all {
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
                "enter" if !e.is_held && p.replacement.read(cx).focus.is_focused(w) => {
                    p.preview(w, cx);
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
        let mut button = crate::button::button(label, text)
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
            .hover(|s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
            .tooltip(super::tip(format!("{text}    Alt+{}", key.to_uppercase())))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |tabs, _, w, cx| {
                tabs.project_option(key, w, cx);
            }));
        if let Some(icon) = icon {
            button = button.child(icon);
        }
        if key.as_bytes()[0].is_ascii_digit() || matches!(key, "a" | "e" | "b" | "x" | "d") {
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
                let relative = if self.flags.all {
                    &hit.path
                } else {
                    hit.path.strip_prefix(&self.root).unwrap_or(&hit.path)
                };
                (
                    icon,
                    hit.line
                        .map(|line| format!("{}:{line}", relative.display()))
                        .unwrap_or_else(|| {
                            if self.scope == Scope::Contents {
                                tr("File names").into()
                            } else {
                                String::new()
                            }
                        }),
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
        if self.confirm_index {
            let action = |label, confirm| {
                super::picker::button(ui, label).on_click(cx.listener(move |tabs, _, w, cx| {
                    if let Some(Panel::Project(panel)) = &mut tabs.panel {
                        panel.answer_index(confirm, w, cx);
                    }
                }))
            };
            return card
                .max_w(px(520.))
                .gap_2()
                .child(tr(
                    "Save a local content index? It can reveal private information.",
                ))
                .child(
                    div()
                        .id("index-folder")
                        .truncate()
                        .tooltip(super::tip(self.root.display().to_string()))
                        .text_color(rgb(ui.link))
                        .child(self.root.display().to_string()),
                )
                .child(
                    div()
                        .text_color(rgb(ui.muted))
                        .child(tr("Y   Confirm     Esc   Cancel")),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(action("Cancel", false))
                        .child(
                            action("Build index", true)
                                .bg(rgb(ui.accent))
                                .text_color(rgb(ui.on_accent)),
                        ),
                );
        }
        let card = card.max_w(px(930.)).h_full().gap_2();
        if let Some(review) = &self.review {
            return review.render(&self.root, card, cx);
        }
        let card = card.child(tabs.search_header(self.action(), self.rows.len().to_string(), cx));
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
        let mut scopes = div().flex().flex_none().items_center().gap_1().flex_wrap();
        if !history {
            scopes = scopes.child(self.option(
                "1",
                "Search filenames only",
                self.scope == Scope::Names,
                Some(crate::icons::checkbox(self.scope == Scope::Names, ui)),
                cx,
            ));
        }
        if self.related.is_none() {
            scopes = scopes.child(div().flex_1()).child(self.option(
                "a",
                if history {
                    "Search all projects"
                } else {
                    "All indexed folders"
                },
                self.flags.all,
                Some(crate::icons::checkbox(self.flags.all, ui)),
                cx,
            ));
        }
        if self.scope == Scope::Contents && !self.flags.all {
            scopes = scopes.child(self.option("e", "Replace", self.replace, None, cx));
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
            if self.scope == Scope::Contents && self.replace {
                let ready = self.complete && !self.rows.is_empty();
                let button = super::picker::button(ui, "Preview changes")
                    .tooltip(super::tip(format!(
                        "{}    Ctrl+Enter",
                        tr("Preview changes")
                    )))
                    .when(!ready, |s| s.opacity(0.5))
                    .on_click(cx.listener(|tabs, _, w, cx| {
                        if let Some(Panel::Project(panel)) = &mut tabs.panel {
                            panel.preview(w, cx);
                        }
                    }));
                card = card.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .child(div().min_w_0().flex_1().child(self.replacement.clone()))
                        .child(button),
                );
            }
            if !history || !self.flags.all {
                let mut filters = div()
                    .flex()
                    .flex_none()
                    .gap_1()
                    .items_center()
                    .when(!self.flags.all, |row| {
                        row.child(self.location_row(cx).flex_1().min_w_0())
                    });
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
            if !history && !self.flags.all {
                card = card.child(
                    div()
                        .flex()
                        .flex_none()
                        .gap_1()
                        .items_center()
                        .child(self.option(
                            "x",
                            "Search index",
                            self.flags.indexed,
                            Some(crate::icons::checkbox(self.flags.indexed, ui)),
                            cx,
                        ))
                        .when_else(
                            self.indexing.is_some(),
                            |row| {
                                row.child(super::picker::button(ui, "Cancel").on_click(
                                    cx.listener(|tabs, _, _, cx| {
                                        if let Some(Panel::Project(panel)) = &mut tabs.panel {
                                            panel.indexing = None;
                                            panel.index_status.clear();
                                            cx.notify();
                                        }
                                    }),
                                ))
                            },
                            |row| {
                                row.child(self.option("b", "Build index", false, None, cx))
                                    .child(self.option("d", "Delete index", false, None, cx))
                            },
                        )
                        .child(
                            div()
                                .id("index-status")
                                .when(!self.index_status.is_empty(), |s| {
                                    s.tooltip(super::tip(self.index_status.clone()))
                                })
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .text_color(rgb(ui.muted))
                                .child(self.index_status.clone()),
                        ),
                );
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
