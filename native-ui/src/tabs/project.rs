//! An explicit local scope. Searching terminal scrollback never opens an agent log.
mod conversation;
mod current;
mod filters;
mod location;
mod memory;
mod picked;
use super::{
    Tabs,
    search_window::{SearchWindow, Section, search_field},
};
use crate::speech::Spoken;
use crate::{
    chat_view::Draft,
    file_index, history,
    i18n::{msg, shortcut, tr},
    platform::shortcuts::{self as keys, alt_key, match_step},
    project_search::{
        self as files, Options,
        replace::{Batch, Replacement},
    },
    theme::{Theme, ui_text},
    views::{Kind, display_path, editor_views, mark_directions, project::menu::Row as FolderRow},
};
use current::Current;
use filters::Filters;
use gladterm_control::Action as Cmd;
use gpui::{
    App, ClipboardItem, Context, Div, Entity, FocusHandle, HighlightStyle, KeyDownEvent, Modifiers,
    MouseButton, Pixels, Role, ScrollStrategy, Stateful, StyledText, Subscription, Task,
    UniformListScrollHandle, Window, div, prelude::*, px, rgb, uniform_list,
};
use location::Location;
pub(super) use memory::Saved;
use serde::{Deserialize, Serialize};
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
// A conversation lists every line, so it needs more.
const LINES: usize = 10_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Names,
    Contents,
    History,
}

impl Scope {
    fn opening(mode: Cmd) -> Self {
        if mode == Cmd::HistorySearch {
            Self::History
        } else {
            Self::Contents
        }
    }
}

enum Row {
    File(files::Hit),
    Message(history::Hit),
}

impl Row {
    /// Files are listed in the order of the search.
    fn time(&self) -> Option<jiff::Timestamp> {
        match self {
            Self::File(_) => None,
            Self::Message(hit) => Some(hit.time),
        }
    }
}

enum Update {
    Rows(Vec<Row>),
    End(Result<(usize, bool), String>),
    Limited,
    Missing(history::Problem),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Flags {
    case: bool,
    word: bool,
    regex: bool,
    hidden: bool,
    ignored: bool,
    all: bool,
    indexed: bool,
}

/// A search from the command line.
#[derive(Default, PartialEq)]
pub(super) struct Preset {
    pub query: Option<String>,
    pub folder: Option<String>,
    pub glob: Option<String>,
    pub names: bool,
    pub case: bool,
    pub word: bool,
    pub regex: bool,
    pub hidden: bool,
    pub ignored: bool,
    pub all: bool,
    pub indexed: bool,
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
    location: Location,
    /// Where the button and the path are, and the focus of the button.
    row: FolderRow,
    source: FocusHandle,
    /// The conversation being searched instead of a folder.
    current: Option<Current>,
    /// The remembered choice is the current conversation, but no Chat was open.
    absent: bool,
    glob: Entity<Draft>,
    filters: Filters,
    bar: filters::Bar,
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
    /// The user went to a row. Until then the first one is selected.
    chosen: bool,
    scroll: UniformListScrollHandle,
    status: String,
    copied: bool,
    detail: Option<conversation::Conversation>,
    reading: Option<Job>,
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

    fn answer_index(&mut self, confirm: bool, w: &mut Window, cx: &mut Context<SearchWindow>) {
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

    fn index(&mut self, build: bool, cx: &mut Context<SearchWindow>) {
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
                let root = crate::platform::files::canonicalize(&root).unwrap_or(root);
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
                let _ = this.update(cx, |search, cx| {
                    let Section::Project(p) = &mut search.section else {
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

    fn preview(&mut self, w: &mut Window, cx: &mut Context<SearchWindow>) {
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
                let _ = this.update_in(cx, |search, w, cx| {
                    let Section::Project(panel) = &mut search.section else {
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
                            w.focus(&search.focus, cx);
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

    fn leave_review(&mut self, w: &mut Window, cx: &mut Context<SearchWindow>) {
        if self.saving() {
            return;
        }
        if self.review.take().is_some_and(|review| review.saved) {
            self.refresh(true, cx);
        }
        w.focus(&self.replacement.read(cx).focus.clone(), cx);
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<SearchWindow>) {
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
            let _ = this.update(cx, |search, cx| {
                let Section::Project(panel) = &mut search.section else {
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
    fn render(&self, root: &std::path::Path, card: Div, cx: &Context<SearchWindow>) -> Div {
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
                .child(crate::speech::news(status)),
        );
        if self.saving.is_none() {
            header = header.child(
                button(ui, if self.saved { "Back" } else { "Cancel" }).on_click(cx.listener(
                    |search, _, w, cx| {
                        if let Section::Project(p) = &mut search.section {
                            p.leave_review(w, cx);
                        }
                    },
                )),
            );
            if !self.batch.edits.is_empty() {
                let label = if self.saved { "Undo" } else { "Replace all" };
                header = header.child(
                    super::picker::action(ui, label, true)
                        .tooltip(super::tip(format!(
                            "{}    {}",
                            tr(label),
                            if self.saved {
                                shortcut("Ctrl+Z")
                            } else {
                                shortcut("Ctrl+Shift+Enter")
                            }
                        )))
                        // Undo takes the place of Replace all.
                        .on_click(crate::button::once(cx.listener(|search, _, _, cx| {
                            if let Section::Project(p) = &mut search.section {
                                p.apply(cx);
                            }
                        }))),
                );
            }
        }
        let list = uniform_list(
            "review-changes",
            self.batch.changes.len(),
            cx.processor(move |search, range: std::ops::Range<usize>, w, cx| {
                let reading = w.is_a11y_active();
                let Section::Project(panel) = &search.section else {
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
                            .role(Role::ListItem)
                            .when(reading, |d| {
                                d.aria_label(format!("{label}\n− {}\n+ {}", row.before, row.after))
                            })
                            .aria_position_in_set(index)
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
                s.child(div().text_color(rgb(ui.warning)).child(crate::speech::text(tr(
                    "Review changes before saving. Only the files shown here will be edited.",
                ))))
            })
            .child(crate::speech::list(
                tr("Review changes"),
                self.batch.changes.len(),
                list.track_scroll(&self.scroll).min_h_0().flex_1(),
            ))
            .children(crate::scrollbar::vertical(&self.scroll, cx))
    }
}

impl Search {
    pub(super) fn fields(&self) -> [&Entity<Draft>; 5] {
        [
            &self.input,
            &self.folder,
            &self.glob,
            &self.replacement,
            &self.bar.session,
        ]
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.fields().iter().any(|e| e.read(cx).composing())
    }

    /// A replacement in progress must finish before its window closes.
    pub(super) fn saving(&self) -> bool {
        self.review.as_ref().is_some_and(|r| r.saving.is_some())
    }

    /// The number of results. A conversation can be open without a search.
    pub(super) fn count(&self) -> String {
        if self.rows.is_empty() && self.current.is_some() {
            return String::new();
        }
        self.rows.len().to_string()
    }

    /// Everything here belongs to one file. There is no query to type.
    pub(super) fn anchored(&self) -> bool {
        self.related.is_some()
    }

    fn query(&self) -> history::Query {
        history::Query {
            text: self.terms[0].clone(),
            case_sensitive: self.flags.case,
            whole_word: self.flags.word,
            regex: self.flags.regex,
            filter: self.filter(),
        }
    }

    /// The next text comes from elsewhere. Query and filters stay.
    pub(super) fn leave_current(&mut self, cx: &mut Context<SearchWindow>) {
        if self.current.is_some() || self.absent {
            self.search_all(false, cx);
        }
    }

    /// Leave the current conversation for all projects or for a folder.
    fn search_all(&mut self, all: bool, cx: &mut Context<SearchWindow>) {
        self.flags.all = all;
        self.current = None;
        self.absent = false;
        self.refresh(true, cx);
    }

    fn refresh(&mut self, force: bool, cx: &mut Context<SearchWindow>) {
        if self.composing(cx) {
            self.location.menu = None;
            return;
        }
        let terms = [&self.input, &self.folder, &self.glob].map(|e| e.read(cx).text().to_owned());
        let session = self.bar.session.read(cx).text().to_owned();
        if !force && terms == self.terms && session == self.filters.session {
            return;
        }
        if self.review.is_some() || self.confirm_index {
            return;
        }
        // Typing closes the menu. A followed folder can change below it.
        if !force && self.terms[1] == terms[1] {
            self.location.menu = None;
            self.remember_folder(cx);
        }
        if self.terms[1] != terms[1] {
            // Only the user leaves the remembered conversation for a folder.
            self.absent &= self.location.assigned(&terms[1]);
            if self.location.edited(&terms[1]) {
                self.reset_index();
            } else {
                self.index_status.clear();
            }
        }
        self.complete = false;
        self.terms = terms;
        self.filters.session = session;
        self.job = None;
        self.reading = None;
        self.detail = None;
        self.selected = 0;
        self.chosen = false;
        self.scroll = Default::default();
        self.rows.clear();
        self.status.clear();
        self.copied = false;
        cx.notify();
        let transcript = match &self.current {
            Some(current) if current.transcript.is_none() => {
                self.status = tr(current.notice).into();
                return;
            }
            Some(current) => current.transcript.clone(),
            None => None,
        };
        let messages = self.query();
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
        if !root.is_absolute() && self.in_folder() {
            self.status = tr("Enter a local folder path.").into();
            return;
        }
        let session = messages.filter.session().is_some();
        if query.is_empty() && self.related.is_none() && self.current.is_none() && !session {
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
        let limit = if transcript.is_some() || session && query.trim().is_empty() {
            LINES
        } else {
            LIMIT
        };
        self.status = tr("Searching…").into();
        let reader = cx.spawn(async move |this, cx| {
            async_io::Timer::after(Duration::from_millis(130)).await;
            let (send, receive) = async_channel::bounded(4);
            let _scan = cx.background_spawn(async move {
                // Let the first result through immediately, then bound the work per UI update.
                let mut batch = Vec::new();
                let mut count = 0;
                // A search of messages keeps the newest ones itself.
                let most = if scope == Scope::History {
                    usize::MAX
                } else {
                    limit
                };
                let mut limited = false;
                let mut problem = None;
                let mut last = Instant::now();
                let mut publish = |row| {
                    count += 1;
                    if count > most {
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
                        Ok(history::related_file(&path, limit, &stopped, emit))
                    } else if let Some(transcript) = transcript {
                        transcript.search(&messages, limit, &stopped, emit)
                    } else {
                        let root = (!flags.all).then_some(root.as_path());
                        history::search(&messages, root, limit, &stopped, emit)
                    };
                    report
                        .map(|report| {
                            limited = report.limited;
                            problem = report.problem;
                            (report.skipped, false)
                        })
                        .map_err(super::find::invalid_pattern)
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
                let _ = send.send_blocking(if limited || count > most {
                    Update::Limited
                } else {
                    Update::End(result)
                });
                if let Some(problem) = problem {
                    let _ = send.send_blocking(Update::Missing(problem));
                }
            });
            while let Ok(update) = receive.recv().await {
                if this
                    .update(cx, |search, cx| {
                        let Section::Project(panel) = &mut search.section else {
                            return;
                        };
                        match update {
                            Update::Rows(rows) => panel.add(rows, limit, cx),
                            Update::Limited => {
                                let text = if scope == Scope::History {
                                    "Showing the newest {} matches. Refine your search."
                                } else {
                                    "Showing the first {} matches. Refine your search."
                                };
                                panel.status = msg(text, &[&limit])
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
                                };
                                if let Some(current) = &panel.current
                                    && !current.notice.is_empty()
                                {
                                    // These results are older than the last F5.
                                    let notice = tr(current.notice);
                                    panel.status = match panel.status.as_str() {
                                        "" => notice.to_owned(),
                                        status => format!("{status} · {notice}"),
                                    };
                                }
                            }
                            Update::End(Err(error)) => panel.status = error,
                            Update::Missing(problem) => {
                                let text = msg(problem.message(), &[&problem.agent.title()]);
                                panel.status = match panel.status.as_str() {
                                    "" => text,
                                    status => format!("{status} · {text}"),
                                };
                            }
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

    /// Put new messages in their place by time. What the user selected or
    /// scrolled to stays where it is on the screen.
    fn add(&mut self, mut rows: Vec<Row>, limit: usize, cx: &App) {
        if self.scope != Scope::History {
            self.rows.append(&mut rows);
            return;
        }
        let above = |index: usize| {
            let time = self.rows.get(index).and_then(Row::time);
            let newer = rows
                .iter()
                .filter(|row| time.is_some() && row.time() > time);
            newer.count()
        };
        let mut scroll = self.scroll.0.borrow_mut();
        let base = scroll.base_handle.clone();
        let offset = base.offset();
        let selected = if self.chosen { above(self.selected) } else { 0 };
        if (self.chosen || offset.y < px(0.)) && !self.rows.is_empty() {
            let height = self.row_height(cx);
            let place = offset.y + height * self.selected as f32;
            let visible = place >= px(0.) && place < base.bounds().size.height;
            let moved = if self.chosen && visible {
                selected
            } else {
                above((-offset.y / height) as usize)
            };
            base.set_offset(gpui::point(offset.x, offset.y - height * moved as f32));
        }
        self.selected += selected;
        if let Some(target) = &mut scroll.deferred_scroll_to_item {
            target.item_index = self.selected;
        }
        drop(scroll);
        self.rows.append(&mut rows);
        // The limit never takes away the selected row.
        let keep = limit.max(self.selected + 1);
        history::newest_first(&mut self.rows, keep, Row::time);
    }

    fn back(&mut self, w: &mut Window, cx: &mut Context<SearchWindow>) {
        self.detail = None;
        self.reading = None;
        if self.related.is_none() {
            w.focus(&self.input.read(cx).focus.clone(), cx);
        }
        cx.notify();
    }

    fn step(&mut self, back: bool) {
        self.reading = None;
        self.copied = false;
        self.chosen = true;
        let n = self.rows.len();
        self.selected = (self.selected + if back { n - 1 } else { 1 }) % n;
        self.scroll
            .scroll_to_item(self.selected, ScrollStrategy::Center);
    }

    pub(super) fn reading_conversation(&self) -> bool {
        self.detail.is_some()
    }

    fn copy(&mut self, cx: &mut Context<SearchWindow>) {
        let text = if let Some(detail) = &self.detail {
            let text = detail.text();
            if text.is_empty() {
                return; // Nothing is selected.
            }
            text
        } else {
            match self.rows.get(self.selected) {
                Some(Row::File(hit)) => hit.path.display().to_string(),
                Some(Row::Message(hit)) => {
                    self.copied = hit.excerpt.line.is_some();
                    let shown = hit.excerpt.line.as_ref();
                    shown.unwrap_or(&hit.excerpt.text).clone()
                }
                None => return,
            }
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.notify();
    }
}

impl Search {
    /// The caller brings its own scope, also if the window follows a terminal.
    pub(super) fn preset(&mut self, preset: Preset, cx: &mut Context<SearchWindow>) {
        self.current = None;
        self.absent = false;
        self.location = Location::default();
        self.flags = Flags {
            case: preset.case,
            word: preset.word,
            regex: preset.regex,
            hidden: preset.hidden,
            ignored: preset.ignored,
            all: preset.all,
            indexed: preset.indexed,
        };
        self.set_filters(Filters::default(), cx);
        if self.scope != Scope::History {
            self.scope = if preset.names {
                Scope::Names
            } else {
                Scope::Contents
            };
        }
        for (field, text) in [
            (&self.input, preset.query),
            (&self.folder, preset.folder),
            (&self.glob, Some(preset.glob.unwrap_or_default())),
        ] {
            if let Some(text) = text {
                field.update(cx, |field, cx| field.set_text(text, cx));
            }
        }
        // A folder that changes also resets the index.
        self.refresh(true, cx);
        if self.flags.indexed != preset.indexed {
            self.flags.indexed = preset.indexed;
            self.refresh(true, cx);
        }
    }

    pub(super) fn new(
        mode: Cmd,
        related: Option<PathBuf>,
        saved: &Saved,
        tabs: &Entity<Tabs>,
        cx: &mut Context<SearchWindow>,
    ) -> Self {
        let (root, waiting) = saved.start(tabs.read(cx), cx);
        let hint = "Enter a local folder path.";
        // Without a clear button, because a search always needs a folder.
        let folder = cx.new(|cx| {
            let mut field = Draft::field("Folder path", hint, cx).localized();
            field.set_text(root.clone(), cx);
            field
        });
        let input = search_field("Search", "Search", &saved.query, cx);
        let glob = search_field("File pattern", "File pattern", &saved.glob, cx);
        let replacement = search_field("Replace", "Replace", &saved.replacement, cx);
        replacement.update(cx, |field, _| field.keep_breaks = true);
        let bar = filters::Bar::new(&saved.filters.session, cx);
        // Nothing here searches for it, but the window remembers it.
        let replaced = cx.observe(&replacement, |_, _, cx| cx.notify());
        let subscriptions = [&input, &folder, &glob, &bar.session].map(|field| {
            cx.observe(field, |search, _, cx| {
                if let Section::Project(p) = &mut search.section {
                    p.refresh(false, cx);
                }
            })
        });
        let mut p = Self {
            input,
            folder,
            location: Location::waiting(waiting.filter(|_| related.is_none())),
            row: Default::default(),
            source: cx.focus_handle(),
            current: None,
            absent: false,
            glob,
            filters: saved.filters.clone(),
            bar,
            replacement,
            replace: false,
            review: None,
            complete: false,
            confirm_index: false,
            indexing: None,
            index_status: String::new(),
            related,
            root: PathBuf::new(),
            _subscriptions: subscriptions.into_iter().chain([replaced]).collect(),
            scope: match Scope::opening(mode) {
                Scope::Contents if saved.names => Scope::Names,
                scope => scope,
            },
            flags: saved.flags,
            // Only another folder than this one resets the index.
            terms: [String::new(), root, String::new()],
            job: None,
            selected: 0,
            chosen: false,
            scroll: Default::default(),
            rows: Vec::new(),
            status: String::new(),
            copied: false,
            detail: None,
            reading: None,
        };
        p.refresh(true, cx);
        p
    }
}

impl SearchWindow {
    fn project_option(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Section::Project(p) = &mut self.section else {
            return false;
        };
        if p.composing(cx) {
            return false;
        }
        p.location.menu = None;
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
                    w.focus(&self.focus, cx);
                    cx.notify();
                } else {
                    p.index(key == "b", cx);
                }
                return true;
            }
            "f" if !p.active_filters(cx).is_empty() => {
                p.clear_filters(cx);
            }
            "a" if p.related.is_none() && p.indexing.is_none() => {
                p.flags.all ^= true;
                p.current = None;
                p.absent = false;
                p.replace = false;
            }
            "c" if p.related.is_none() => p.flags.case ^= true,
            "r" if p.related.is_none() => p.flags.regex ^= true,
            "w" if p.related.is_none() => p.flags.word ^= true,
            "h" if p.scope != Scope::History => p.flags.hidden ^= true,
            "i" if p.scope != Scope::History => p.flags.ignored ^= true,
            _ => return false,
        }
        p.refresh(true, cx);
        w.focus(&p.input.read(cx).focus.clone(), cx);
        true
    }

    fn open_result(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Section::Project(p) = &mut self.section else {
            return;
        };
        if p.composing(cx) {
            return;
        }
        let Some(row) = p.rows.get(index) else {
            return;
        };
        p.selected = index;
        p.chosen = true;
        match row {
            Row::File(hit) => {
                let root = if p.flags.all {
                    hit.path.parent().unwrap().to_path_buf()
                } else {
                    p.root.clone()
                };
                let hit = hit.clone();
                p.remember_folder(cx);
                let opened = self.main.update(cx, |tabs, w, cx| {
                    if let Some(reason) = tabs.blocked(cx) {
                        return Err(reason);
                    }
                    if hit.directory {
                        let views = tabs.files_at_path(tabs.builtin(Kind::Files), w, cx);
                        views.update(cx, |v, cx| {
                            v.pin_directory(cx);
                            v.navigate(hit.path, cx);
                        });
                    } else {
                        let views = tabs.ensure_views(Kind::Editor, w, cx);
                        views.update(cx, |v, cx| {
                            v.open_location(root, hit.path, hit.line, hit.column, cx)
                        });
                    }
                    Ok(())
                });
                if let Ok(Err(reason)) = opened {
                    p.status = tr(reason).into();
                }
                cx.notify();
            }
            Row::Message(hit) => {
                let hit = hit.clone();
                p.open_conversation(hit, w, cx);
            }
        }
    }

    pub(super) fn project_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if !e.prefer_character_input
            && (self.filter_menu_key(e, w, cx)
                || self.location_key(e, w, cx)
                || self.next_stop(e, w, cx))
        {
            cx.stop_propagation();
            return;
        }
        if self.on_filter(e, w) {
            return;
        }
        let copies = self.copies(e, w, cx);
        let Section::Project(p) = &mut self.section else {
            return;
        };
        if crate::platform::input::types_character(e, cx) || p.composing(cx) {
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
        if let Some(key) = alt_key(e) {
            if !e.is_held && self.project_option(key, w, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if copies {
            p.copy(cx);
        } else if let Some(back) = match_step(k)
            && p.detail.is_none()
            && !p.rows.is_empty()
        {
            p.step(back);
        } else if m == Modifiers::secondary_key(cx) && key == "l" && p.can_choose_place() {
            self.edit_location(w, cx);
        } else if key == "tab"
            && (m == Modifiers::default() || m == Modifiers::shift())
            && p.detail.is_some()
        {
            // The window has the keyboard for the messages.
            if self.focus.is_focused(w) {
                crate::button::step(m.shift, w, cx);
            } else {
                w.focus(&self.focus, cx);
            }
        } else if (m == Modifiers::default() || m == Modifiers::shift())
            && let Some(page) = &mut p.detail
            && page.key(key, m.shift, w, cx)
        {
            w.focus(&self.focus, cx);
        } else if m == Modifiers::default() {
            match key {
                "escape" if p.detail.is_some() || p.reading.is_some() => p.back(w, cx),
                // The key that closed the menu can still be held.
                "escape" if e.is_held => {}
                "escape" => self.close(w, cx),
                "f5" if !e.is_held => {
                    p.back(w, cx);
                    p.read_current(cx);
                }
                "up" | "down" if !p.rows.is_empty() => p.step(key == "up"),
                "enter" if !e.is_held && p.replacement.read(cx).focus.is_focused(w) => {
                    p.preview(w, cx);
                }
                "enter" if !e.is_held && p.folder.read(cx).focus.is_focused(w) => {
                    p.remember_folder(cx);
                    w.focus(&p.input.read(cx).focus.clone(), cx)
                }
                "enter" if !e.is_held && p.detail.is_none() => {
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
        cx: &Context<SearchWindow>,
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
            .tooltip(super::tip(format!(
                "{text}    {}",
                keys::label(&format!("Alt+{}", key.to_uppercase()))
            )))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |search, _, w, cx| {
                search.project_option(key, w, cx);
            }));
        if let Some(icon) = icon {
            button = button.child(icon);
        }
        if key.as_bytes()[0].is_ascii_digit() || matches!(key, "a" | "e" | "b" | "x" | "d") {
            button = button.child(div().truncate().child(text));
        }
        button
    }

    fn row_height(&self, cx: &App) -> Pixels {
        let lines = if self.scope == Scope::Names { 1. } else { 2. };
        (ui_text(cx) + px(6.)) * lines + px(14.)
    }

    fn result(&self, index: usize, cx: &Context<SearchWindow>) -> Stateful<Div> {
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
                        .map(|line| format!("{}:{line}", display_path(relative)))
                        .unwrap_or_else(|| {
                            if self.scope == Scope::Contents {
                                tr("File names").into()
                            } else {
                                String::new()
                            }
                        }),
                    display_path(&hit.path),
                    &hit.text,
                    Some(hit.matched.clone()),
                )
            }
            Row::Message(hit) => {
                let who = filters::sender_name(hit.role);
                // Some conversations record no time or folder.
                let join = |parts: &[&str], separator| {
                    let parts = parts.iter().copied().filter(|part| !part.is_empty());
                    parts.collect::<Vec<_>>().join(separator)
                };
                let cwd = hit
                    .cwd
                    .as_deref()
                    .map_or_else(String::new, |path| path.display().to_string());
                let short = hit.session.split('-').next().unwrap_or_default();
                // An ID of OpenCode has no parts.
                let short = short.get(..12).unwrap_or(short);
                let time = history::local_time(&hit.timestamp);
                (
                    hit.detector()
                        .map_or_else(|| crate::icon!("bot", 17.), |agent| agent.mark(17.)),
                    if self.current.is_none() {
                        join(&[who, &time, short], " · ")
                    } else {
                        join(&[who, &time], " · ")
                    },
                    join(&[&hit.agent, &cwd, &time, &hit.session], "\n"),
                    &hit.excerpt.text,
                    hit.excerpt.matched.clone(),
                )
            }
        };
        // The logo is the only place that names the agent.
        let spoken = match &self.rows[index] {
            Row::Message(hit) => format!("{} · {label}: {text}", hit.agent),
            Row::File(_) if label.is_empty() => text.clone(),
            Row::File(_) => format!("{label}: {text}"),
        };
        let project = match &self.rows[index] {
            Row::Message(hit) if self.flags.all || self.related.is_some() => {
                conversation::project(hit.cwd.as_deref(), cx)
            }
            _ => None,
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
            .aria_label(spoken.clone())
            .aria_selected(self.selected == index)
            .aria_position_in_set(index)
            // The first result would interrupt typing.
            .said_when(self.chosen && self.selected == index, spoken)
            .h(self.row_height(cx))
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
                        s.child(
                            div()
                                .flex()
                                .gap_3()
                                .child(div().truncate().text_color(rgb(ui.link)).child(label))
                                .children(project),
                        )
                    })
                    .child(div().truncate().child({
                        let text = mark_directions(text).into_owned();
                        StyledText::new(text).with_highlights(highlights)
                    })),
            )
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |search, _, w, cx| search.open_result(index, w, cx)))
    }

    pub(super) fn render(&self, card: Div, cx: &Context<SearchWindow>) -> Div {
        let ui = Theme::get(cx).ui();
        if self.confirm_index {
            let action = |label, confirm| {
                super::picker::button(ui, label).on_click(cx.listener(move |search, _, w, cx| {
                    if let Section::Project(panel) = &mut search.section {
                        panel.answer_index(confirm, w, cx);
                    }
                }))
            };
            return card
                .gap_2()
                .child(crate::speech::text(tr(
                    "Save a local content index? It can reveal private information.",
                )))
                .child(
                    div()
                        .id("index-folder")
                        .truncate()
                        .tooltip(super::tip(self.root.display().to_string()))
                        .text_color(rgb(ui.link))
                        .child(crate::speech::text(self.root.display().to_string())),
                )
                .child(
                    div()
                        .text_color(rgb(ui.muted))
                        .child(crate::speech::text(tr("Y   Confirm     Esc   Cancel"))),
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
        let card = card.gap_2();
        if let Some(review) = &self.review {
            return review.render(&self.root, card, cx);
        }
        if let Some(page) = &self.detail {
            return page.render(card, cx);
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
        if !history {
            scopes = scopes.child(div().flex_1()).child(self.option(
                "a",
                "All indexed folders",
                self.flags.all,
                Some(crate::icons::checkbox(self.flags.all, ui)),
                cx,
            ));
        }
        if self.scope == Scope::Contents && !self.flags.all {
            scopes = scopes.child(self.option("e", "Replace", self.replace, None, cx));
        }
        let mut card = card.when(!history, |card| card.child(scopes));
        if let Some(path) = &self.related {
            card = card.child(div().truncate().text_color(rgb(ui.link)).child(
                crate::speech::text(format!(
                    "{} · {}",
                    tr("Related conversations"),
                    path.display()
                )),
            ));
        } else {
            let query = div()
                .flex()
                .items_center()
                .flex_none()
                .gap_1()
                .child(div().min_w_0().flex_1().child(self.input.clone()))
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
            card = card.child(query);
            if self.scope == Scope::Contents && self.replace {
                let ready = self.complete && !self.rows.is_empty();
                let button = super::picker::button(ui, "Preview changes")
                    .tooltip(super::tip(format!(
                        "{}    {}",
                        tr("Preview changes"),
                        shortcut("Ctrl+Enter")
                    )))
                    .when(!ready, |s| crate::button::disabled(s).opacity(0.5))
                    .on_click(cx.listener(|search, _, w, cx| {
                        if let Section::Project(panel) = &mut search.section {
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
            let mut filters = div()
                .flex()
                .flex_none()
                .gap_1()
                .items_center()
                .when(history || !self.flags.all, |row| {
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
            if history {
                card = card.child(self.filter_row(cx));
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
                                    cx.listener(|search, _, _, cx| {
                                        if let Section::Project(panel) = &mut search.section {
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
                                .child(crate::speech::text(self.index_status.clone())),
                        ),
                );
            }
            if history
                && self.current.is_none()
                && self.terms[0].is_empty()
                && self.filters.session.trim().is_empty()
            {
                card = card.child(div().flex_none().whitespace_normal().text_color(rgb(ui.muted)).child(crate::speech::text(tr("Search visible messages in the local history of Claude Code, Codex, OpenCode and Antigravity. A private index with the text of prompts and replies stays on this computer."))));
            }
        }
        card = card.children(self.filter_hint(cx));
        let results = uniform_list(
            "project-results",
            self.rows.len(),
            cx.processor(|search, range: std::ops::Range<usize>, _, cx| {
                let Section::Project(p) = &search.section else {
                    return Vec::new();
                };
                range.map(|index| p.result(index, cx)).collect::<Vec<_>>()
            }),
        );
        let hint = !self.copied && self.status.is_empty();
        let footer = if self.copied {
            tr("Copied full line").to_owned()
        } else if hint {
            tr("Up/Down   Select     Enter   Jump     Ctrl C   Copy     F5   Refresh     Esc   Back").to_owned()
        } else {
            self.status.clone()
        };
        card.child(crate::speech::list(
            tr("Search"),
            self.rows.len(),
            results.track_scroll(&self.scroll).min_h_0().flex_1(),
        ))
        .children(crate::scrollbar::vertical(&self.scroll, cx))
        .child(
            div()
                .id("search-footer")
                .text_color(rgb(ui.muted))
                .truncate()
                .tooltip(super::tip(footer.clone()))
                .child(if hint {
                    crate::speech::text(footer).into_any_element()
                } else {
                    crate::speech::news(footer).into_any_element()
                }),
        )
    }
}
