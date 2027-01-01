//! Git of the project on a host: what changed since the last commit, and the
//! history. The host runs Git and this only reads its answers.
use super::{HostView, open, plain, refused};
use crate::{
    button::{mode, switch},
    chat_view::Draft,
    i18n::tr,
    tabs::{Route, path_end},
    theme::UiColors,
    views::{
        browser::tool,
        data::{
            Document,
            git::{self as log, source::listed},
        },
        explorer,
        git::{commit_row, lane_color, selectable},
        note, tip,
    },
    wire::host::{HostPath, Output, Root},
};
use crop::Rope;
use gpui::{
    Context, Div, Entity, ScrollStrategy, Stateful, Task, UniformListScrollHandle, div, prelude::*,
    px, rgb, uniform_list,
};
use std::{collections::BTreeMap, io, ops::Range};

/// What the upper half of the view lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Files,
    Changes,
    History,
}

/// What a patch is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Subject {
    File(HostPath),
    Commit(String),
}

#[derive(Debug, PartialEq)]
struct Change {
    status: char,
    path: HostPath,
}

enum List {
    Changes(Vec<Change>),
    History(Box<Document>),
}

pub(super) struct Patch {
    pub subject: Subject,
    pub partial: bool,
    code: Entity<Draft>,
    empty: bool,
}

impl Patch {
    pub fn code(&self) -> Option<&Entity<Draft>> {
        (!self.empty).then_some(&self.code)
    }
}

#[derive(Default)]
pub(super) struct Git {
    pub mode: Mode,
    /// Dropping it ends Git on the host.
    pub loading: Option<Task<()>>,
    list: Option<List>,
    scroll: UniformListScrollHandle,
    selected: Option<Subject>,
    pub error: Option<String>,
    /// What the user chose last. Its patch can still be on its way.
    pub asked: Option<Subject>,
    /// It stands in the place of a file.
    pub patch: Option<Patch>,
}

impl Git {
    /// Another folder has other lists.
    pub fn forget(&mut self) {
        *self = Self {
            mode: self.mode,
            ..Self::default()
        };
    }

    fn count(&self) -> usize {
        match &self.list {
            Some(List::Changes(changes)) => changes.len(),
            Some(List::History(page)) => page.rows.len(),
            None => 0,
        }
    }

    fn subject(&self, at: usize) -> Option<Subject> {
        Some(match self.list.as_ref()? {
            List::Changes(changes) => Subject::File(changes.get(at)?.path.clone()),
            List::History(page) => Subject::Commit(page.rows.get(at)?.commit.clone()?),
        })
    }

    fn position(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        (0..self.count()).find(|at| self.subject(*at).as_ref() == Some(selected))
    }

    /// Add the next page to the history.
    fn extend(&mut self, next: Document) {
        let Some(List::History(page)) = &mut self.list else {
            return;
        };
        let (Some(history), Some(more)) = (&mut page.history, next.history) else {
            return;
        };
        history.next = more.next;
        history.columns = history.columns.max(more.columns);
        history.graph.extend(more.graph);
        page.rows.extend(next.rows);
    }
}

/// Each file once, compared with the last commit like its patch.
fn changes(output: Output) -> Result<Vec<Change>, String> {
    let mut found = BTreeMap::new();
    for item in listed(output.text, output.truncated)? {
        let path = item.path.strip_prefix(&output.prefix);
        let path = path.ok_or_else(|| tr("Use Git in the terminal for this repository."))?;
        // A nested repository ends with a slash.
        let path = HostPath::default().join(path.trim_end_matches('/'));
        let status = found.entry(path).or_insert(item.status);
        if item.status == 'D' {
            *status = 'D';
        }
    }
    let change = |(path, status)| Change { status, path };
    Ok(found.into_iter().map(change).collect())
}

fn page(output: Output, cursor: log::Cursor) -> Result<Document, String> {
    log::read_log((output.text, output.truncated), cursor)
}

async fn list(route: Route, root: Root, mode: Mode) -> io::Result<List> {
    let mut files = open(&route, &root).await?;
    if mode == Mode::Changes {
        let changes = changes(files.git_status().await?);
        return changes.map(List::Changes).map_err(io::Error::other);
    }
    let page = page(files.git_history(0).await?, log::Cursor::default());
    Ok(List::History(Box::new(page.map_err(io::Error::other)?)))
}

async fn next(route: Route, root: Root, cursor: log::Cursor) -> io::Result<Document> {
    let mut files = open(&route, &root).await?;
    page(files.git_history(cursor.offset).await?, cursor).map_err(io::Error::other)
}

async fn patch(route: Route, root: Root, subject: Subject) -> io::Result<(Rope, bool)> {
    let mut files = open(&route, &root).await?;
    let output = match &subject {
        Subject::File(path) => files.git_change(path).await?,
        Subject::Commit(id) => files.git_commit(id).await?,
    };
    let text = log::readable(output.text, matches!(subject, Subject::Commit(_)));
    Ok((Rope::from(text), output.truncated))
}

impl HostView {
    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.git.mode == mode {
            return;
        }
        self.git = Git {
            mode,
            asked: self.git.asked.take(),
            patch: self.git.patch.take(),
            ..Git::default()
        };
        self.list_git(cx);
        cx.notify();
    }

    /// What is on screen stays until the new list is here.
    pub(super) fn list_git(&mut self, cx: &mut Context<Self>) {
        self.git.loading = None;
        let (Some(tree), true) = (&self.tree, self.git.mode != Mode::Files) else {
            return;
        };
        let work = list(self.route.clone(), tree.root.clone(), self.git.mode);
        let work = cx.background_spawn(work);
        self.git.loading = Some(cx.spawn(async move |this, cx| {
            let list = work.await;
            let _ = this.update(cx, |view, cx| {
                view.listed(list, cx);
            });
        }));
    }

    fn listed(&mut self, result: io::Result<List>, cx: &mut Context<Self>) {
        self.git.loading = None;
        self.git.error = None;
        self.reached(result.as_ref().err());
        match result {
            Ok(list) => self.git.list = Some(list),
            Err(error) => {
                // The old list can be from a repository that is gone.
                if refused(&error) {
                    self.git.list = None;
                }
                self.git.error = Some(self.explain(&error));
            }
        }
        cx.notify();
    }

    fn extend_history(&mut self, cx: &mut Context<Self>) {
        let Some(List::History(page)) = &mut self.git.list else {
            return;
        };
        let cursor = page
            .history
            .as_mut()
            .and_then(|history| history.next.take());
        let (Some(cursor), Some(tree)) = (cursor, &self.tree) else {
            return;
        };
        let work = next(self.route.clone(), tree.root.clone(), cursor);
        let work = cx.background_spawn(work);
        self.git.loading = Some(cx.spawn(async move |this, cx| {
            let next = work.await;
            let _ = this.update(cx, |view, cx| {
                view.git.loading = None;
                view.reached(next.as_ref().err());
                match next {
                    Ok(next) => view.git.extend(next),
                    Err(error) => view.git.error = Some(view.explain(&error)),
                }
                cx.notify();
            });
        }));
    }

    /// What is on screen stays until the patch is here.
    pub(super) fn read_patch(&mut self, subject: Subject, cx: &mut Context<Self>) {
        let Some(tree) = &self.tree else {
            return;
        };
        let work = patch(self.route.clone(), tree.root.clone(), subject.clone());
        let work = cx.background_spawn(work);
        self.asked = None;
        self.git.asked = Some(subject.clone());
        self.file_error = None;
        self.percent = None;
        self.reading = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |view, cx| {
                view.reading = None;
                view.reached(result.as_ref().err());
                match result {
                    Ok((text, partial)) => view.show_patch(subject, text, partial, cx),
                    Err(error) => view.file_error = Some(view.explain(&error)),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The same patch stays where it was.
    fn show_patch(&mut self, subject: Subject, text: Rope, partial: bool, cx: &mut Context<Self>) {
        let empty = text.is_empty();
        let old = self.git.patch.take().filter(|old| old.subject == subject);
        let code = if let Some(old) = old {
            old.code.update(cx, |code, cx| code.show_version(text, cx));
            old.code
        } else {
            self.close_file(cx);
            let focus = self.text_focus.clone();
            cx.new(|cx| Draft::code(text, "patch.diff".into(), focus, cx).fixed())
        };
        self.git.asked = Some(subject.clone());
        self.git.patch = Some(Patch {
            subject,
            partial,
            code,
            empty,
        });
        self.mark_found(cx);
    }

    fn choose_git(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(subject) = self.git.subject(at) else {
            return;
        };
        self.select_git(at, cx);
        match (subject, &self.git.list) {
            // All of it is new, so there is no patch.
            (Subject::File(path), Some(List::Changes(changes))) if changes[at].status == '?' => {
                self.read(path, cx);
            }
            (subject, _) => self.read_patch(subject, cx),
        }
    }

    fn select_git(&mut self, at: usize, cx: &mut Context<Self>) {
        self.git.selected = self.git.subject(at);
        self.git.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn git_key(&mut self, key: &str, held: bool, cx: &mut Context<Self>) -> bool {
        let count = self.git.count();
        let page = || explorer::page_lines(&self.git.scroll, count);
        let at = self.git.position();
        let to = match (key, at) {
            ("down", at) => at.map_or(0, |at| at + 1),
            ("up", at) => at.map_or(0, |at| at.saturating_sub(1)),
            ("pagedown", at) => at.map_or(0, |at| at + page()),
            ("pageup", at) => at.map_or(0, |at| at.saturating_sub(page())),
            ("home", _) => 0,
            ("end", _) => count,
            ("enter", Some(at)) if !held => {
                self.choose_git(at, cx);
                return true;
            }
            _ => return false,
        };
        if count > 0 {
            self.select_git(to.min(count - 1), cx);
        }
        true
    }

    /// The path or the ID of what is selected in the list.
    pub(super) fn chosen_git(&self) -> Option<String> {
        let tree = self.tree.as_ref()?;
        match self.git.selected.as_ref()? {
            Subject::File(path) => Some(tree.root.folder.text(path)),
            Subject::Commit(id) => Some(id.clone()),
        }
    }

    pub(super) fn modes(&self, cx: &Context<Self>) -> Div {
        let modes = [
            ("Files", crate::icon!("folder", 16.), Mode::Files),
            ("Changes", crate::icon!("git-branch", 16.), Mode::Changes),
            ("History", crate::icon!("clock", 16.), Mode::History),
        ];
        switch(2., cx).children(modes.map(|(label, icon, to)| {
            let selected = self.git.mode == to;
            mode(label, icon, 24., selected, cx)
                .aria_toggled(selected.into())
                .on_click(cx.listener(move |view, _, _, cx| view.set_mode(to, cx)))
        }))
    }

    fn change_row(
        &self,
        at: usize,
        change: &Change,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let status = change.status;
        let tone = match status {
            'A' | '?' => lane_color(2, ui),
            'D' | 'U' => ui.error,
            _ => ui.link,
        };
        let path = plain(change.path.text());
        let selected = self.git.position() == Some(at);
        let row = div().id(("host-change", at));
        selectable(row, format!("{status} {path}"), selected, ui)
            .aria_position_in_set(at)
            .h(explorer::row_height(cx))
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .cursor_pointer()
            .hover(move |row| row.bg(rgb(ui.hover)))
            .tooltip(tip(path.clone()))
            .child(
                div()
                    .w(px(12.))
                    .flex_none()
                    .text_color(rgb(tone))
                    .child(status.to_string()),
            )
            .child(path_end(path).flex_1())
    }

    fn git_rows(
        &mut self,
        range: Range<usize>,
        ui: UiColors,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let count = self.git.count();
        if range.end + 12 >= count && self.git.loading.is_none() {
            self.extend_history(cx);
        }
        let range = range.start..range.end.min(count);
        let row = |at: usize| {
            let row = match self.git.list.as_ref()? {
                List::Changes(changes) => self.change_row(at, changes.get(at)?, ui, cx),
                List::History(page) => {
                    let selected = self.git.selected == self.git.subject(at);
                    commit_row(at, &page.rows[at], page.history.as_ref()?, selected, ui, cx)
                }
            };
            let subject = self.git.subject(at);
            Some(row.on_click(cx.listener(move |view, _, _, cx| {
                // The rows can have moved since they were drawn.
                let at = (0..view.git.count()).find(|at| view.git.subject(*at) == subject);
                if let Some(at) = at {
                    view.choose_git(at, cx);
                }
            })))
        };
        range.filter_map(row).collect()
    }

    pub(super) fn git_list(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let pane = div().flex_1().min_h_0().flex().flex_col();
        let count = self.git.count();
        let (name, empty) = match &self.git.list {
            Some(List::Changes(_)) => ("Changes", "No changes"),
            Some(List::History(_)) => ("History", "No commits for this selection."),
            None => return pane,
        };
        if count == 0 {
            return pane.child(note(ui, tr(empty)));
        }
        let rows = uniform_list(
            name,
            count,
            cx.processor(move |view, range, _, cx| view.git_rows(range, ui, cx)),
        );
        let rows = rows.track_scroll(&self.git.scroll).flex_1().min_h_0();
        pane.child(crate::speech::list(tr(name), count, rows))
            .children(crate::scrollbar::vertical(&self.git.scroll, cx))
    }

    pub(super) fn patch(&self, patch: &Patch, ui: UiColors, cx: &Context<Self>) -> Div {
        let label = match &patch.subject {
            Subject::File(path) => self.label(path),
            Subject::Commit(id) => format!("{}:{}", self.host, &id[..8]),
        };
        let close = tool("Close", crate::icon!("x", 15.), ui);
        let bar = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .child(path_end(label).flex_1())
            .when(!patch.empty, |bar| {
                let search = crate::icons::search().size(px(15.));
                let find = tool("Find", div().child(search.text_color(rgb(ui.text))), ui);
                let copy = tool("Copy", crate::icon!("copy", 15.), ui);
                bar.child(find.on_click(cx.listener(|view, _, w, cx| view.open_find(w, cx))))
                    .child(copy.on_click(cx.listener(|view, _, _, cx| view.copy_text(cx))))
            })
            .child(close.on_click(cx.listener(|view, _, _, cx| {
                view.close_file(cx);
                cx.notify();
            })));
        let pane = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(rgb(ui.border))
            .child(bar);
        if patch.empty {
            return pane.child(note(ui, tr("No changes")));
        }
        let code = div().flex_1().min_h_0().flex().flex_col();
        pane.children(self.find.as_ref().map(|find| self.find_bar(find, ui, cx)))
            .child(code.child(patch.code.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(text: &str, prefix: &str) -> Result<Vec<(char, String)>, String> {
        let output = Output {
            text: text.replace('|', "\0"),
            truncated: false,
            prefix: prefix.into(),
        };
        let pair = |change: &Change| (change.status, change.path.text().to_owned());
        Ok(changes(output)?.iter().map(pair).collect())
    }

    #[test]
    fn every_changed_file_has_one_row() {
        let line = |xy: &str, path: &str| format!("1 {xy} N... 100644 100644 100644 a b {path}|");
        let text = [
            "# branch.head main|".into(),
            line("MM", "sub/both"),
            line("AD", "sub/gone"),
            line("D.", "sub/only index"),
            "? sub/only index|? sub/nested/|".into(),
        ];
        let text = text.concat();
        let found = status(&text, "sub/").unwrap();
        let expected = [
            ('M', "both"),
            ('D', "gone"),
            ('?', "nested"),
            ('D', "only index"),
        ];
        assert_eq!(found, expected.map(|(status, path)| (status, path.into())));
        // The host may not name anything outside of the folder.
        assert!(status(&text, "other/").is_err());
        assert!(status("? sub/../x|", "sub/").is_err());
    }

    #[test]
    fn another_folder_keeps_only_the_mode() {
        let mut git = Git {
            mode: Mode::History,
            list: Some(List::Changes(vec![])),
            selected: Some(Subject::Commit("a".into())),
            ..Git::default()
        };
        git.forget();
        assert!(git.mode == Mode::History && git.list.is_none() && git.selected.is_none());
    }
}
