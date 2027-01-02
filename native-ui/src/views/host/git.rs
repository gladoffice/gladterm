//! Git of the project on a host: what changed since the last commit, and the
//! history. The host runs Git and this only reads its answers.
use super::{
    HostView, open, plain, refused,
    save::{Stamp, first},
};
use crate::{
    button::{mode, switch},
    chat_view::Draft,
    i18n::{msg, tr},
    tabs::{Route, path_end},
    theme::UiColors,
    views::{
        browser::tool,
        data::{
            Document, Row,
            git::{self as log, source::listed},
        },
        explorer,
        git::{commit_row, lane_color, selectable},
        note, notice, tip,
    },
    wire::host::{HostFolder, HostPath, Output, Root},
};
use crop::Rope;
use gpui::{
    Context, Div, Entity, ScrollStrategy, Stateful, Task, UniformListScrollHandle, Window, div,
    prelude::*, px, rgb, uniform_list,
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

/// The history has no more rows, so that its memory has a limit.
const COMMITS: usize = 10_000;

#[derive(Debug, PartialEq)]
struct Change {
    status: char,
    path: HostPath,
}

struct Changes {
    files: Vec<Change>,
    /// Whether Git named others that cannot be asked for, as they are not UTF-8.
    left_out: bool,
}

enum List {
    Changes(Changes),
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
    /// The last row on screen when the next page was asked for. Only after the user
    /// scrolled, a page that was stopped or failed is asked for again.
    asked_at: Option<usize>,
    selected: Option<Subject>,
    pub error: Option<String>,
    /// Whether the text below waits for the list, which says what to show of it.
    again: bool,
    /// What the user chose last, if that was here. It can still be on its way, and
    /// a new file is open as a text.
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

    /// Only the patch on screen stays asked for, or a text if that was `asked` for
    /// as a text. The request for a patch has no file there.
    pub fn ask_for_shown(&mut self, asked: Option<&HostPath>, shown: Option<&HostPath>) {
        let text = shown.is_some() && asked == shown;
        self.asked = match &self.patch {
            Some(patch) => Some(patch.subject.clone()),
            None => self.asked.take().filter(|_| text),
        };
    }

    pub fn has_list(&self) -> bool {
        self.list.is_some()
    }

    fn count(&self) -> usize {
        match &self.list {
            Some(List::Changes(changes)) => changes.files.len(),
            Some(List::History(page)) => page.rows.len(),
            None => 0,
        }
    }

    fn subject(&self, at: usize) -> Option<Subject> {
        Some(match self.list.as_ref()? {
            List::Changes(changes) => Subject::File(changes.files.get(at)?.path.clone()),
            List::History(page) => Subject::Commit(page.rows.get(at)?.commit.clone()?),
        })
    }

    fn position(&self) -> Option<usize> {
        self.find(self.selected.as_ref()?)
    }

    fn find(&self, subject: &Subject) -> Option<usize> {
        match (self.list.as_ref()?, subject) {
            (List::Changes(changes), Subject::File(path)) => {
                let files = &changes.files;
                files.iter().position(|change| change.path == *path)
            }
            (List::History(page), Subject::Commit(id)) => {
                let is = |row: &Row| row.commit.as_ref() == Some(id);
                page.rows.iter().position(is)
            }
            _ => None,
        }
    }

    /// What to show again below the list, and whether as a plain text. Only a file
    /// that was chosen here follows its status. `file` is the one open as a text.
    fn look_again(&self, file: Option<&HostPath>) -> Option<(Subject, bool)> {
        let Some(subject) = self.asked.clone() else {
            return Some((Subject::File(file?.clone()), true));
        };
        let status = match &self.list {
            Some(List::Changes(changes)) => self.find(&subject).map(|at| changes.files[at].status),
            _ => None,
        };
        let text = status.map_or(file.is_some(), |status| status == '?');
        Some((subject, text))
    }

    /// The path or the ID of what is selected in the list on screen. `found` is
    /// about a search in its place. Without a selection, Files means its folder.
    pub fn chosen(
        &self,
        folder: &HostFolder,
        found: Option<Option<&HostPath>>,
        file: Option<&HostPath>,
    ) -> Option<String> {
        match (found, self.mode) {
            (Some(found), _) => Some(folder.text(found?)),
            (None, Mode::Files) => Some(folder.text(file.unwrap_or(&HostPath::default()))),
            _ => Some(match self.selected.as_ref()? {
                Subject::File(path) => folder.text(path),
                Subject::Commit(id) => id.clone(),
            }),
        }
    }

    /// Show another list. What was selected can be gone.
    fn replace(&mut self, list: Option<List>) {
        self.list = list;
        self.asked_at = None;
        if self.position().is_none() {
            self.selected = None;
        }
    }

    /// Where the next page starts, unless there is none or it has been asked for.
    fn next(&mut self, end: usize) -> Option<log::Cursor> {
        let Some(List::History(page)) = &self.list else {
            return None;
        };
        let count = page.rows.len();
        if end + 12 < count {
            self.asked_at = None;
            return None;
        }
        if self.loading.is_some() || count >= COMMITS || self.asked_at == Some(end) {
            return None;
        }
        let next = page.history.as_ref()?.next.clone()?;
        self.asked_at = Some(end);
        Some(next)
    }

    /// Whether older commits are missing for good.
    fn is_cut(&self) -> bool {
        let Some(List::History(page)) = &self.list else {
            return false;
        };
        let history = page.history.as_ref();
        page.rows.len() >= COMMITS && history.is_some_and(|history| history.next.is_some())
    }

    /// Add the next page to the history.
    fn extend(&mut self, next: Document) {
        let Some(List::History(page)) = &mut self.list else {
            return;
        };
        let (Some(history), Some(more)) = (&mut page.history, next.history) else {
            return;
        };
        self.asked_at = None;
        history.next = more.next;
        history.columns = history.columns.max(more.columns);
        history.graph.extend(more.graph);
        page.rows.extend(next.rows);
    }
}

/// Each file once, compared with the last commit like its patch.
fn changes(output: Output) -> Result<Changes, String> {
    let mut found = BTreeMap::new();
    let (items, left_out) = listed(&output.text, output.truncated)?;
    for item in items {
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
    Ok(Changes {
        files: found.into_iter().map(change).collect(),
        left_out,
    })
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

/// Refuse while a save of `unknown` could still come. Its old patch would look like
/// the result.
async fn patch(
    route: Route,
    root: Root,
    subject: Subject,
    unknown: Option<HostPath>,
) -> io::Result<(Rope, bool)> {
    let mut files = open(&route, &root).await?;
    if let Some(path) = unknown.filter(|path| Subject::File(path.clone()) == subject) {
        files.read(&path, 0, true, |_| true, |_| ()).await?;
    }
    let output = match &subject {
        Subject::File(path) => files.git_change(path).await?,
        Subject::Commit(id) => files.git_commit(id).await?,
    };
    let commit = matches!(subject, Subject::Commit(_));
    let text = log::readable(output.text, output.truncated, commit);
    Ok((Rope::from(text), output.truncated))
}

impl HostView {
    pub(super) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        // It stands in the place of the list.
        self.leave_search(cx);
        if self.git.mode == mode {
            return;
        }
        let again = self.git.again;
        self.git = Git {
            mode,
            asked: self.git.asked.take(),
            patch: self.git.patch.take(),
            ..Git::default()
        };
        self.list_git(cx);
        if again {
            self.preview_again(cx);
        }
        cx.notify();
    }

    /// What is on screen stays until the new list is here.
    pub(super) fn list_git(&mut self, cx: &mut Context<Self>) {
        self.git.loading = None;
        self.git.again = false;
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
        self.reached(result.as_ref().err());
        match result {
            Ok(list) => {
                self.git.error = None;
                self.git.replace(Some(list));
            }
            Err(error) => {
                // The old list can be from a repository that is gone.
                if refused(&error) {
                    self.git.replace(None);
                }
                self.git.error = Some(self.explain(&error));
            }
        }
        // What was chosen meanwhile is new.
        if std::mem::take(&mut self.git.again) && self.reading.is_none() {
            self.preview_again(cx);
        }
        cx.notify();
    }

    /// Load what is below the list again. In Changes that waits for the new list.
    /// Unsaved text is only compared with its file, whatever Git says about that.
    pub(super) fn preview_again(&mut self, cx: &mut Context<Self>) {
        if self.protected(cx) {
            if let Some(path) = self.file.as_ref().map(|file| file.path.clone()) {
                // This ends the request for a patch.
                self.ask_for_shown();
                self.read(path, None, cx);
            }
            return;
        }
        if self.git.mode == Mode::Changes && self.git.loading.is_some() {
            self.git.again = true;
            self.reading = None;
            return;
        }
        match self.git.look_again(self.asked.as_ref()) {
            Some((Subject::File(path), true)) => self.read(path, None, cx),
            Some((subject, _)) => self.read_patch(subject, None, cx),
            None => {}
        }
    }

    fn extend_history(&mut self, end: usize, cx: &mut Context<Self>) {
        let (Some(cursor), Some(tree)) = (self.git.next(end), &self.tree) else {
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
                    Ok(next) => {
                        view.git.error = None;
                        view.git.extend(next);
                    }
                    Err(error) => view.git.error = Some(view.explain(&error)),
                }
                cx.notify();
            });
        }));
    }

    /// What is on screen stays until the patch is here. Unsaved text stays even
    /// then, unless it is what the user has `given_up`.
    pub(super) fn read_patch(
        &mut self,
        subject: Subject,
        given_up: Option<Stamp>,
        cx: &mut Context<Self>,
    ) {
        let Some(tree) = &self.tree else {
            return;
        };
        // The end of a save says what the file is.
        if self.saving() {
            return;
        }
        let file = self.file.as_ref().filter(|_| self.unknown());
        let unknown = file.map(|file| file.path.clone());
        let work = patch(
            self.route.clone(),
            tree.root.clone(),
            subject.clone(),
            unknown,
        );
        let work = cx.background_spawn(work);
        self.asked = None;
        self.git.asked = Some(subject.clone());
        self.percent = None;
        self.jump = None;
        self.reading = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |view, cx| {
                view.reading = None;
                view.reached(result.as_ref().err());
                match result {
                    Ok(_) if view.keeps(given_up.as_ref(), cx) => {
                        // The user has typed while the patch was loading.
                        view.ask_for_shown();
                        view.file_error = Some(first());
                    }
                    Ok((text, partial)) => {
                        view.file_error = None;
                        view.show_patch(subject, text, partial, cx);
                    }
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

    fn choose_git(&mut self, at: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(subject) = self.git.subject(at) else {
            return;
        };
        self.select_git(at, cx);
        self.drop_location(cx);
        match (&subject, &self.git.list) {
            // All of it is new, so there is no patch.
            (Subject::File(path), Some(List::Changes(changes)))
                if changes.files[at].status == '?' =>
            {
                let path = path.clone();
                let here = self.shows(&path);
                let go = |view: &mut Self, given_up, cx: &mut Context<Self>| {
                    view.git.asked = Some(subject);
                    view.read(path, given_up, cx);
                };
                if here {
                    go(self, None, cx);
                } else {
                    self.leave(w, cx, go);
                }
            }
            _ => self.leave(w, cx, |view, given_up, cx| {
                view.read_patch(subject, given_up, cx);
            }),
        }
    }

    fn select_git(&mut self, at: usize, cx: &mut Context<Self>) {
        self.git.selected = self.git.subject(at);
        self.git.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        cx.notify();
    }

    pub(super) fn git_key(
        &mut self,
        key: &str,
        held: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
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
                self.choose_git(at, w, cx);
                return true;
            }
            _ => return false,
        };
        if count > 0 {
            self.select_git(to.min(count - 1), cx);
        }
        true
    }

    pub(super) fn modes(&self, cx: &Context<Self>) -> Div {
        let modes = [
            ("Files", crate::icon!("folder", 16.), Mode::Files),
            ("Changes", crate::icon!("git-branch", 16.), Mode::Changes),
            ("History", crate::icon!("clock", 16.), Mode::History),
        ];
        switch(2., cx).children(modes.map(|(label, icon, to)| {
            let selected = self.search.is_none() && self.git.mode == to;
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
        let selected = matches!(&self.git.selected, Some(Subject::File(p)) if *p == change.path);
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
        self.extend_history(range.end, cx);
        let range = range.start..range.end.min(count);
        let row = |at: usize| {
            let row = match self.git.list.as_ref()? {
                List::Changes(changes) => self.change_row(at, changes.files.get(at)?, ui, cx),
                List::History(page) => {
                    let selected = self.git.selected == self.git.subject(at);
                    commit_row(at, &page.rows[at], page.history.as_ref()?, selected, ui, cx)
                }
            };
            let subject = self.git.subject(at);
            Some(row.on_click(cx.listener(move |view, _, w, cx| {
                // The rows can have moved since they were drawn.
                let at = subject.as_ref().and_then(|subject| view.git.find(subject));
                if let Some(at) = at {
                    view.choose_git(at, w, cx);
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
        let left_out = match &self.git.list {
            Some(List::Changes(changes)) if changes.left_out => {
                Some(tr("Some names are not shown.").to_owned())
            }
            _ if self.git.is_cut() => Some(msg("Showing the newest {} commits.", &[&COMMITS])),
            _ => None,
        };
        let left_out = left_out.map(|text| notice(ui, &text));
        if count == 0 {
            let empty = left_out.is_none().then(|| note(ui, tr(empty)));
            return pane.children(empty).children(left_out);
        }
        let rows = uniform_list(
            name,
            count,
            cx.processor(move |view, range, _, cx| view.git_rows(range, ui, cx)),
        );
        let rows = rows.track_scroll(&self.git.scroll).flex_1().min_h_0();
        pane.child(crate::speech::list(tr(name), count, rows))
            .children(crate::scrollbar::vertical(&self.git.scroll, cx))
            .children(left_out)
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
        Ok(changes(output)?.files.iter().map(pair).collect())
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
        assert_eq!(status("? sub/../x|", "sub/").unwrap(), []);
    }

    #[test]
    fn one_odd_name_does_not_hide_the_others() {
        let found = |text: &str| {
            let text = text.replace('|', "\0");
            let (truncated, prefix) = (false, String::new());
            changes(Output {
                text,
                truncated,
                prefix,
            })
            .unwrap()
        };
        let odd = found("? a\tb\nc|? plain|");
        assert_eq!(odd.files[0].path.text(), "a\tb\nc");
        assert!(odd.files.len() == 2 && !odd.left_out);
        // Git is asked by name, and this one came without its bytes.
        let lossy = found("? a\u{fffd}|? plain|");
        assert!(lossy.files.len() == 1 && lossy.left_out);
    }

    fn history(from: usize, rows: usize, more: bool) -> Document {
        let row = |n: usize| Row {
            commit: Some(n.to_string()),
            ..Row::default()
        };
        Document {
            rows: (from..from + rows).map(row).collect(),
            history: Some(Box::new(log::History {
                next: more.then(log::Cursor::default),
                ..Default::default()
            })),
            ..Document::default()
        }
    }

    fn list(page: Document) -> Option<List> {
        Some(List::History(Box::new(page)))
    }

    #[test]
    fn a_page_that_did_not_arrive_is_asked_for_again_after_scrolling() {
        let mut git = Git::default();
        git.replace(list(history(0, 200, true)));
        assert!(git.next(100).is_none());
        assert!(git.next(200).is_some());
        // Nothing arrived. Drawing the same rows again asks for nothing.
        assert!(git.next(200).is_none());
        assert!(git.next(199).is_some());
        // After a look at the start, the same end asks again.
        assert!(git.next(20).is_none() && git.next(199).is_some());
        git.extend(history(200, 200, true));
        assert_eq!(git.count(), 400);
        assert!(git.next(400).is_some() && !git.is_cut());
        git.extend(history(400, COMMITS - 400, true));
        assert!(git.next(COMMITS).is_none() && git.is_cut());
        git.replace(list(history(0, COMMITS, false)));
        assert!(!git.is_cut());
    }

    #[test]
    fn a_list_of_files_that_was_cut_is_not_an_empty_patch() {
        let cut = ":100644 100644 a b M\0file".to_owned();
        assert!(log::readable(cut.clone(), true, false).contains("too many changes"));
        let commit = format!("Commit: a\n\nSubject\n\0\n{cut}");
        let text = log::readable(commit, true, true);
        assert!(text.contains("Subject") && text.contains("too many changes"));
        // Of a message that was cut, nobody knows the files.
        let text = log::readable("Commit: a\n\nlong".into(), true, true);
        assert!(text.ends_with("long\n\n"));
        assert_eq!(log::readable(String::new(), false, false), "");
    }

    fn changed(files: &[(char, &str)]) -> Option<List> {
        let change = |(status, name): &(char, &str)| Change {
            status: *status,
            path: HostPath::default().join(name),
        };
        Some(List::Changes(Changes {
            files: files.iter().map(change).collect(),
            left_out: false,
        }))
    }

    #[test]
    fn a_refreshed_file_shows_what_its_new_status_has() {
        let path = HostPath::default().join("a");
        let file = Subject::File(path.clone());
        let mut git = Git {
            mode: Mode::Changes,
            asked: Some(file.clone()),
            ..Git::default()
        };
        git.replace(changed(&[('A', "a")]));
        git.selected = Some(file.clone());
        assert_eq!(git.look_again(None), Some((file.clone(), false)));
        git.replace(changed(&[('?', "a")]));
        assert_eq!(git.look_again(None), Some((file.clone(), true)));
        // The text of a new file gives way to a patch, unless something else opened
        // it. What is selected in the list does not matter.
        assert_eq!(git.look_again(Some(&path)), Some((file.clone(), true)));
        git.replace(changed(&[('A', "a")]));
        assert_eq!(git.look_again(Some(&path)), Some((file.clone(), false)));
        git.asked = None;
        assert_eq!(git.look_again(Some(&path)), Some((file.clone(), true)));
        assert_eq!(git.look_again(None), None);
    }

    #[test]
    fn a_canceled_patch_is_not_asked_for_again() {
        let [a, b] = ["a", "b"].map(|name| HostPath::default().join(name));
        let asked = |subject: &HostPath| Git {
            asked: Some(Subject::File(subject.clone())),
            ..Git::default()
        };
        // Its own file is open as a text, or another one, or nothing.
        for (subject, shown) in [(&a, Some(&a)), (&b, Some(&a)), (&b, None)] {
            let mut git = asked(subject);
            git.ask_for_shown(None, shown);
            assert!(git.asked.is_none());
            let text = shown.map(|path| (Subject::File(path.clone()), true));
            assert_eq!(git.look_again(shown), text);
        }
        // So is a text in the place of another one.
        let mut git = asked(&b);
        git.ask_for_shown(Some(&b), Some(&a));
        assert!(git.asked.is_none());
        // A text that was opened here still follows its status.
        let mut git = asked(&a);
        git.ask_for_shown(Some(&a), Some(&a));
        assert_eq!(git.asked, Some(Subject::File(a)));
    }

    #[test]
    fn copy_takes_only_what_is_selected_on_screen() {
        let folder = HostFolder::new("/srv").unwrap();
        let [a, b] = ["a", "b"].map(|name| HostPath::default().join(name));
        let mut git = Git::default();
        assert_eq!(git.chosen(&folder, None, None).unwrap(), "/srv");
        assert_eq!(git.chosen(&folder, None, Some(&a)).unwrap(), "/srv/a");
        git.mode = Mode::Changes;
        git.replace(changed(&[('M', "b")]));
        git.selected = git.subject(0);
        assert_eq!(git.chosen(&folder, None, Some(&a)).unwrap(), "/srv/b");
        let found = git.chosen(&folder, Some(Some(&a)), Some(&b));
        assert_eq!(found.unwrap(), "/srv/a");
        assert_eq!(git.chosen(&folder, Some(None), Some(&a)), None);
        git.replace(changed(&[]));
        assert_eq!(git.chosen(&folder, None, Some(&a)), None);
    }

    #[test]
    fn a_selection_that_is_gone_is_forgotten() {
        let mut git = Git::default();
        git.replace(list(history(0, 2, false)));
        git.selected = git.subject(1);
        git.replace(list(history(1, 2, false)));
        assert_eq!(git.position(), Some(0));
        git.replace(list(history(2, 2, false)));
        assert!(git.selected.is_none());
    }

    #[test]
    fn another_folder_keeps_only_the_mode() {
        let mut git = Git {
            mode: Mode::History,
            list: Some(List::History(Box::default())),
            selected: Some(Subject::Commit("a".into())),
            ..Git::default()
        };
        git.forget();
        assert!(git.mode == Mode::History && git.list.is_none() && git.selected.is_none());
    }
}
