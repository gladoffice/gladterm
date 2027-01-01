//! Single-file staging and index-only commits alongside the existing patch viewer.
mod control;
mod keys;
mod tools;
use super::{
    super::follow::{LONG_PAUSE, PAUSE, Step},
    cursor::Place,
    *,
};
use crate::{
    chat_view::Draft,
    platform::files,
    tabs::dialog::{Dialog, Outcome, Prompt},
};
pub(crate) use control::GitTarget;
pub(in crate::views) use control::repository;
use data::git::source::{Action, Blame, Branch, Group, Hunks, Item, Repo};
use gpui::{App, Window};
pub(super) use tools::Attribution;

#[derive(Default)]
pub(super) struct Source {
    repo: Option<Arc<Repo>>,
    rows: Vec<Line>,
    patch: Option<usize>,
    hunks: Option<Arc<Hunks>>,
    branches: Option<Load<Vec<Branch>>>,
    scroll: UniformListScrollHandle,
    /// The selected file. The same path can also be in another group.
    selected: Cursor<(Group, String)>,
    /// The name of the selected branch.
    branch: Cursor<String>,
    committed: bool,
    writing: bool,
    stale: bool,
    /// Another view changed the repository while this one was loading. An open
    /// patch has to follow too.
    behind: bool,
}

#[derive(Clone, Copy)]
enum Line {
    Header(Group, usize),
    File(usize),
}

impl Source {
    fn install(&mut self, repo: Repo) {
        // The same path in another repository is another file.
        let same = |old: &Arc<Repo>| old.root == repo.root;
        if !self.repo.as_ref().is_some_and(same) {
            self.selected = Cursor::default();
            self.branch = Cursor::default();
        }
        let old = std::mem::take(&mut self.rows);
        let mut start = 0;
        for files in repo.items.chunk_by(|a, b| a.group == b.group) {
            self.rows.push(Line::Header(files[0].group, files.len()));
            self.rows
                .extend((start..start + files.len()).map(Line::File));
            start += files.len();
        }
        if let Some(before) = self.repo.replace(Arc::new(repo)) {
            self.keep_place(&before, &old);
        }
    }

    /// The first visible file stays where it is in a list that was scrolled.
    fn keep_place(&self, before: &Repo, old: &[Line]) {
        let scroll = self.scroll.0.borrow();
        let offset = scroll.base_handle.offset();
        let Some(size) = scroll.last_item_size.filter(|_| offset.y < px(0.)) else {
            return;
        };
        fn files<'a>(repo: &'a Repo, rows: &[Line]) -> Vec<(usize, (Group, &'a str))> {
            let key = |i: usize| (repo.items[i].group, repo.items[i].path.as_str());
            let rows = rows.iter().enumerate();
            rows.filter_map(|(row, line)| match line {
                Line::File(i) => Some((row, key(*i))),
                Line::Header(..) => None,
            })
            .collect()
        }
        let height = size.contents.height / old.len().max(1) as f32;
        let new = files(self.repo.as_ref().unwrap(), &self.rows);
        let new: HashMap<_, _> = new.into_iter().map(|(row, key)| (key, row)).collect();
        let mut visible = files(before, old)
            .into_iter()
            .filter(|(row, _)| offset.y + height * *row as f32 > -height);
        if let Some((from, to)) = visible.find_map(|(row, key)| Some((row, *new.get(&key)?))) {
            let y = offset.y + height * (from as f32 - to as f32);
            scroll
                .base_handle
                .set_offset(point(offset.x, y.min(px(0.))));
        }
    }

    fn select(&mut self, index: usize) {
        if let Some(item) = self.repo.as_ref().and_then(|repo| repo.items.get(index)) {
            self.selected.set((item.group, item.path.clone()));
        }
    }

    /// A patch or the branches cover the list of changes.
    fn covered(&self) -> bool {
        self.patch.is_some() || self.branches.is_some()
    }

    /// The file of the open patch.
    fn patch_key(&self) -> Option<(Group, String)> {
        let item = &self.repo.as_ref()?.items[self.patch?];
        Some((item.group, item.path.clone()))
    }

    fn index(&self, (group, path): &(Group, String)) -> Option<usize> {
        let mut items = self.repo.as_ref()?.items.iter();
        items.position(|i| i.group == *group && i.path == *path)
    }

    fn find(&self, key: &(Group, String)) -> Option<usize> {
        let index = self.index(key)?;
        opens(&self.repo.as_ref()?.items[index]).then_some(index)
    }

    /// Git sorts the paths of each group.
    fn place(&self, items: &[Item]) -> Option<Place> {
        self.selected.place(items.len(), |i, (group, path)| {
            let item = &items[i];
            (item.group, &item.path).cmp(&(*group, path))
        })
    }
}

/// Whether the list can show the patch of a file.
fn opens(item: &Item) -> bool {
    !item.blocked && item.group != Group::Conflicts
}

impl Panel {
    /// The changed file whose patch is open from Source Control.
    pub(in crate::views) fn patch_path(&self) -> Option<&str> {
        let source = self.source.as_ref()?;
        Some(&source.repo.as_ref()?.items[source.patch?].path)
    }
}

impl super::Panel {
    /// The repository whose changes Source Control lists.
    pub(in crate::views) fn listed(&self) -> Option<&Repo> {
        self.source.as_ref()?.repo.as_deref()
    }
}

impl Views {
    pub(in crate::views) fn select_repository(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        if root == self.root {
            return;
        }
        let panel = &self.git_panel;
        let source = panel.source.as_ref();
        let held = if panel
            .draft
            .as_ref()
            .is_some_and(|d| d.read(cx).composing() || !d.read(cx).text().is_empty())
        {
            Some(tr("Commit message"))
        } else if source.is_some_and(|s| s.writing) {
            Some(tr("Source Control"))
        } else if source.is_some_and(|s| s.branches.is_some()) {
            Some(tr("Branches"))
        } else {
            None
        };
        if let Some(reason) = held {
            self.pin_directory(cx);
            self.notice = Some(format!(
                "{} · {reason} · {}",
                tr("Fixed folder"),
                display_path(&self.root)
            ));
            return;
        }
        let source_open = source.is_some();
        self.file_scope = false;
        self.root = root;
        self.reset_git();
        if source_open {
            self.open_source(cx);
        } else {
            self.load_visible(cx);
        }
    }

    /// The buttons act on the repository that Git found. A folder that lost its
    /// own repository belongs to an outer one, so name that one in the address.
    fn show_repository(&mut self, root: &Path, cx: &mut Context<Self>) {
        let changed = tr("The repository changed. Refresh and review your changes.");
        let draft = self.git_panel.draft.as_ref();
        let written = draft.is_some_and(|draft| !draft.read(cx).text().is_empty());
        if self.root == root {
            self.notice.take_if(|notice| !written && notice == changed);
            return;
        }
        if written {
            // The message was written for the other repository.
            self.notice = Some(changed.into());
        }
        self.relocate_root(root.to_owned(), cx);
        self.follow_repository(cx);
    }

    pub(in crate::views) fn message_focused(&self, w: &Window, cx: &App) -> bool {
        let draft = self.git_panel.draft.as_ref();
        self.git_panel.source_open()
            && draft.is_some_and(|draft| draft.read(cx).focus.is_focused(w))
    }

    /// The commit message that somebody wrote and has not used.
    pub(crate) fn commit_message(&self, cx: &App) -> Option<String> {
        let text = self.git_panel.draft.as_ref()?.read(cx).text();
        self.has_commit_message(cx).then(|| text.to_owned())
    }

    pub(crate) fn has_commit_message(&self, cx: &App) -> bool {
        let draft = self.git_panel.draft.as_ref();
        draft.is_some_and(|draft| !draft.read(cx).text().trim().is_empty())
    }

    pub(in crate::views) fn message_composing(&self, cx: &App) -> bool {
        let draft = self.git_panel.draft.as_ref();
        draft.is_some_and(|draft| draft.read(cx).canceling_composition())
    }

    pub(super) fn open_source(&mut self, cx: &mut Context<Self>) {
        if let Some(source) = &self.git_panel.source {
            let stale = source.stale;
            self.close_source_patch(cx);
            if stale {
                self.refresh_git_source(cx);
            }
            return;
        }
        self.git_panel.clear();
        self.file_scope = false;
        self.git = Mode::History;
        self.page = Some(Load::Message(String::new()));
        self.git_panel.source = Some(Box::default());
        self.git_panel.draft.get_or_insert_with(|| {
            cx.new(|cx| {
                let mut field = Draft::pane_field("Commit message", cx).localized();
                field.keep_breaks = true;
                field.composer.as_mut().unwrap().rows = 6;
                field
            })
        });
        self.refresh_git_source(cx);
    }

    /// The message stays while the language changes.
    pub(in crate::views) fn translate_draft(&self, cx: &mut Context<Self>) {
        let text = tr("Commit message");
        let old = |field: &Draft| {
            field
                .composer
                .as_ref()
                .is_some_and(|c| c.placeholder != text)
        };
        if let Some(draft) = &self.git_panel.draft
            && old(draft.read(cx))
        {
            draft.update(cx, |field, _| {
                field.composer.as_mut().unwrap().placeholder = text.into();
            });
        }
    }

    fn close_source_patch(&mut self, cx: &mut Context<Self>) {
        if let Some(source) = &mut self.git_panel.source
            && (source.patch.take().is_some() || source.branches.take().is_some())
        {
            self.page = Some(Load::Message(String::new()));
            source.hunks = None;
            self.git_panel.files = false;
            cx.notify();
        }
    }

    // A saved file cannot change blame, which shows HEAD. Keep an open patch or
    // branch list in place and reload the changes on Back.
    pub(in crate::views) fn files_changed(&mut self, cx: &mut Context<Self>) {
        if self.git_panel.blame.is_some() {
            return;
        }
        if let Some(source) = &mut self.git_panel.source {
            source.stale = true;
        }
        self.reload_stale(cx);
    }

    /// Load the changes again if something happened while nobody saw their list
    /// or while it was loading.
    pub(in crate::views) fn reload_stale(&mut self, cx: &mut Context<Self>) {
        if self.git_panel.loading.is_none()
            && let Some(source) = &self.git_panel.source
            && (source.behind || source.stale && self.visible && !source.covered())
        {
            self.reload_source(source.behind, cx);
        }
    }

    /// Load the changes once more without a word, and exchange them only if they
    /// differ. Behind an open patch or list of branches they follow on Back, and only
    /// another branch shows at once.
    pub(super) fn check_source(&mut self, outside: bool, cx: &mut Context<Self>) -> Step {
        let Some(source) = &mut self.git_panel.source else {
            return Step::Done;
        };
        let covered = source.covered();
        source.stale |= covered;
        let shown = source.repo.clone();
        if outside && (covered || shown.is_none()) {
            return Step::Done;
        }
        let root = self.root.clone();
        if covered {
            let job = cx.background_spawn(async move { (data::git::branch(&root), root) });
            let check = cx.spawn(async move |this, cx| {
                let (branch, root) = job.await;
                let _ = this.update(cx, |v, cx| {
                    if v.root == root {
                        v.follow_branch(branch, cx);
                    }
                });
            });
            return Step::Check(check, PAUSE);
        }
        let job = cx.background_spawn(async move { Repo::load(&root) });
        let check = cx.spawn(async move |this, cx| {
            let Ok(new) = job.await else {
                return;
            };
            let _ = this.update(cx, |v, cx| {
                if v.git_panel.loading.is_some() {
                    return;
                }
                let Some(source) = &mut v.git_panel.source else {
                    return;
                };
                let (repo, current) = match (&shown, &source.repo) {
                    (Some(repo), Some(current)) => (repo, current),
                    // Git works again.
                    (None, None) => return v.refresh_git_source(cx),
                    _ => return,
                };
                if !Arc::ptr_eq(current, repo) || v.root != new.root || repo.same_files(&new) {
                    return;
                }
                let branch = new.branch.clone();
                if source.covered() {
                    source.stale = true;
                } else {
                    source.install(new);
                }
                v.follow_branch(Some(branch), cx);
                cx.notify();
            });
        });
        Step::Check(check, if outside { LONG_PAUSE } else { PAUSE })
    }

    /// Show the current branch. An open list marks it too, so it loads again if it
    /// has another one.
    fn follow_branch(&mut self, branch: Option<String>, cx: &mut Context<Self>) {
        let source = self.git_panel.source.as_ref();
        let listed = source.filter(|source| source.branches.is_some());
        let repo = listed.and_then(|source| source.repo.as_ref());
        let old =
            branch.is_some() && repo.is_some_and(|repo| branch.as_ref() != Some(&repo.branch));
        self.set_head(branch, cx);
        if old {
            self.reload_source(true, cx);
        }
    }

    /// Load the changes and show their list.
    pub(crate) fn refresh_git_source(&mut self, cx: &mut Context<Self>) {
        self.reload_source(false, cx);
    }

    /// With `stay`, an open patch or list of branches is loaded again too. The
    /// list of changes shows if the file has none any more.
    pub(super) fn reload_source(&mut self, stay: bool, cx: &mut Context<Self>) {
        if !self.git_panel.source_open() {
            return;
        }
        if self.git_panel.loading.is_some() {
            if let Some(source) = &mut self.git_panel.source {
                source.stale = true;
                source.behind |= stay;
            }
            return;
        }
        if let Some(blame) = &self.git_panel.blame {
            self.show_blame(blame.path.clone(), cx);
            return;
        }
        self.recheck_place();
        self.follow_repository(cx);
        if !stay {
            self.close_source_patch(cx);
        }
        if let Some(source) = &mut self.git_panel.source {
            source.stale = false;
            source.behind = false;
        }
        let root = self.root.clone();
        let job = cx.background_spawn(async move { Repo::load(&root) });
        self.git_panel.failure = None;
        self.git_panel.loading = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.git_panel.loading = None;
                let Some(source) = &v.git_panel.source else {
                    return;
                };
                // Back can have closed them in the meantime.
                let patch = source.patch_key();
                let branches = source.branches.is_some();
                v.close_source_patch(cx);
                if let Ok(repo) = &result {
                    v.show_repository(&repo.root, cx);
                    v.set_head(Some(repo.branch.clone()), cx);
                }
                let source = v.git_panel.source.as_mut().unwrap();
                match result {
                    Ok(repo) => {
                        source.install(repo);
                        let index = patch.and_then(|key| source.find(&key));
                        if let Some(index) = index {
                            v.source_patch(index, false, cx);
                        } else if branches {
                            v.open_branches(cx);
                        }
                    }
                    Err(error) => {
                        source.repo = None;
                        v.git_panel.failure = Some(error);
                    }
                }
                v.reload_stale(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Show the patch of a file. With `keys`, its first hunk is selected.
    fn source_patch(&mut self, index: usize, keys: bool, cx: &mut Context<Self>) {
        let Some(source) = &mut self.git_panel.source else {
            return;
        };
        let Some(repo) = source.repo.clone() else {
            return;
        };
        if self.git_panel.loading.is_some() {
            return;
        }
        source.patch = Some(index);
        source.select(index);
        self.git_panel.failure = None;
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job =
            cx.background_spawn(async move { process::cancelable(flag, || repo.patch(index)) });
        let task = cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                let page = match result {
                    Ok((doc, hunks)) => {
                        let widest = widest_row(&doc.rows);
                        let mut page = Preview::new(doc, widest);
                        if keys {
                            page.line = Cursor::new(hunks.as_ref().map(Hunks::first));
                        }
                        v.git_panel.source.as_mut().unwrap().hunks = hunks.map(Arc::new);
                        Load::Ready(Page::Preview(Box::new(page)))
                    }
                    Err(error) => Load::Message(error),
                };
                v.page = Some(page);
                cx.notify();
            });
        });
        self.page = Some(Load::Pending { _task: task });
        cx.notify();
    }

    fn confirm_commit(&mut self, w: &Window, cx: &mut Context<Self>) {
        let panel = &mut self.git_panel;
        if panel.loading.is_some() {
            return;
        }
        let Some(repo) = panel.source.as_ref().and_then(|s| s.repo.clone()) else {
            return;
        };
        let draft = panel.draft.as_ref().unwrap().read(cx);
        if draft.composing() {
            return;
        }
        let message = draft.text().to_owned();
        if message.trim().is_empty() {
            panel.failure = Some(tr("Enter a commit message.").into());
            cx.notify();
            return;
        }
        let view = cx.weak_entity();
        Dialog::open(
            tr("Commit staged changes?"),
            format!(
                "{} · {}\n{}",
                display_path(&repo.root),
                repo.branch,
                message
            ),
            Prompt::Confirm {
                action: tr("Commit staged"),
                warning: Some(
                    tr("Only saved changes in the staging area will be committed.").into(),
                ),
            },
            w,
            cx,
            move |_, _, _, cx| {
                view.update(cx, |v, cx| {
                    let current = v.git_panel.source.as_ref().and_then(|s| s.repo.as_ref());
                    if !current.is_some_and(|current| current.same_changes(&repo))
                        || v.git_panel.loading.is_some()
                    {
                        anyhow::bail!(
                            "{}",
                            tr("The repository changed. Refresh and review your changes.")
                        );
                    }
                    v.apply_git(Action::Commit(message.clone()), cx);
                    Ok(Outcome::Done)
                })?
            },
        );
    }

    fn apply_git(&mut self, action: Action, cx: &mut Context<Self>) {
        let panel = &mut self.git_panel;
        if panel.loading.is_some() {
            return;
        }
        let Some(source) = &mut panel.source else {
            return;
        };
        let Some(repo) = source.repo.clone() else {
            return;
        };
        source.committed = false;
        let edited: Vec<PathBuf> = editor_views(cx)
            .iter()
            .flat_map(|editor| {
                let paths = editor.read(cx).dirty_documents(cx);
                paths.map(|(path, _)| path.to_owned()).collect::<Vec<_>>()
            })
            .collect();
        source.writing = true;
        let root = repo.root.clone();
        let job = cx.background_spawn(async move {
            let result = if leaves_edits(&repo, &action, &edited) {
                Err(tr("Save or discard your edits first.").into())
            } else {
                repo.apply(&action)
            };
            (result, action)
        });
        panel.failure = None;
        panel.loading = Some(cx.spawn(async move |this, cx| {
            let (result, action) = job.await;
            let _ = this.update(cx, |v, cx| {
                let panel = &mut v.git_panel;
                panel.loading = None;
                panel.source.as_mut().unwrap().writing = false;
                match result {
                    Ok(()) => {
                        if let Action::Commit(message) = action {
                            panel.source.as_mut().unwrap().committed = true;
                            panel.draft.as_ref().unwrap().update(cx, |draft, cx| {
                                if draft.text() == message {
                                    draft.set_text(String::new(), cx);
                                }
                            });
                        }
                        v.refresh_git_source(cx);
                        Views::git_changed(&root, cx);
                        for git in git_views(cx) {
                            if git.entity_id() != cx.entity_id()
                                && git.read(cx).root.starts_with(&root)
                            {
                                git.update(cx, |v, cx| {
                                    if v.git_panel.source_open() {
                                        v.reload_source(true, cx);
                                    } else if v.visible {
                                        v.git_panel.clear();
                                        v.refresh(cx);
                                    }
                                });
                            }
                        }
                    }
                    Err(error) => {
                        // Something can have changed meanwhile.
                        v.reload_stale(cx);
                        v.git_panel.failure = Some(error);
                        v.git_panel.recheck();
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn toggle_file(&mut self, index: usize, cx: &mut Context<Self>) {
        // Keep the patch if the change cannot start yet.
        if self.git_panel.loading.is_some() {
            return;
        }
        self.close_source_patch(cx);
        self.apply_git(Action::Toggle(index), cx);
    }

    pub(super) fn source_bar(&self, bar: Div, ui: UiColors, cx: &Context<Self>) -> Div {
        let source = self.git_panel.source.as_ref().unwrap();
        let label = source
            .repo
            .as_ref()
            .and_then(|r| Some(mark_directions(&r.items[source.patch?].path).into_owned()));
        bar.when(
            source.patch.is_none() && source.branches.is_none() && source.repo.is_some(),
            |bar| {
                bar.child(
                    button(ui, "Branches", false)
                        .on_click(cx.listener(|v, _, _, cx| v.open_branches(cx))),
                )
            },
        )
        .when(source.patch.is_some() || source.branches.is_some(), |bar| {
            bar.child(
                button(ui, "Back", false).on_click(cx.listener(|v, _, _, cx| v.open_source(cx))),
            )
        })
        .when_some(label, |bar, label| {
            bar.child(
                div()
                    .id("git-patch")
                    .max_w(px(150.))
                    .truncate()
                    .text_color(rgb(ui.muted))
                    .tooltip(tip(label.clone()))
                    .child(label),
            )
        })
        .when_some(source.patch, |bar, index| {
            let repo = source.repo.as_ref().unwrap();
            if !repo.conflicts() && matches!(self.page.as_ref(), Some(Load::Ready(_))) {
                let enabled = self.git_panel.loading.is_none();
                bar.child(stage_button(&repo.items[index], enabled, ui, cx))
            } else {
                bar
            }
        })
    }

    pub(in crate::views) fn source_control(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let panel = &self.git_panel;
        if let Some(blame) = &panel.blame {
            return self.blame_page(blame, ui, cx);
        }
        let source = panel.source.as_ref().unwrap();
        if let Some(branches) = &source.branches {
            return self.branch_page(branches, ui, cx);
        }
        if source.patch.is_some() {
            return self.document(ui, cx);
        }
        let mut content = div().flex_1().min_h_0().flex().flex_col();
        let Some(repo) = &source.repo else {
            return content.child(note(ui, panel.failure.as_deref().unwrap_or(tr("Loading…"))));
        };
        let busy = panel.loading.is_some();
        let conflicts = repo.conflicts();
        let can_commit =
            !busy && !conflicts && repo.items.first().is_some_and(|i| i.group == Group::Staged);
        content = content.child(
            strip(ui, cx)
                .py_1()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(panel.draft.as_ref().unwrap().clone()),
                )
                .child(
                    button(ui, "Commit staged", can_commit)
                        .when(!can_commit, |button| {
                            crate::button::disabled(button).opacity(0.5)
                        })
                        .when(can_commit, |button| {
                            button.on_click(cx.listener(|v, _, w, cx| v.confirm_commit(w, cx)))
                        }),
                ),
        );
        let list = uniform_list(
            "source-control",
            source.rows.len(),
            cx.processor(move |views, range: std::ops::Range<usize>, _, cx| {
                let Some(source) = &views.git_panel.source else {
                    return Vec::new();
                };
                let Some(repo) = &source.repo else {
                    return Vec::new();
                };
                range
                    .filter_map(|index| {
                        let line = source.rows.get(index)?;
                        // A press on a file never ends on another one that took
                        // its place.
                        let id = match *line {
                            Line::Header(group, _) => format!("{group:?}"),
                            Line::File(i) => {
                                format!("{:?} {}", repo.items[i].group, repo.items[i].path)
                            }
                        };
                        let row = div()
                            .id(id)
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .h((crate::theme::pane_text(cx) + px(8.)).max(px(26.)));
                        Some(match *line {
                            Line::Header(group, count) => {
                                let label = match group {
                                    Group::Staged => "Staged changes",
                                    Group::Changes => "Changes",
                                    Group::Untracked => "Untracked files",
                                    Group::Conflicts => "Merge conflicts",
                                };
                                row.role(gpui::Role::Heading)
                                    .aria_label(format!("{} ({count})", tr(label)))
                                    .bg(rgb(ui.panel))
                                    .child(tr(label))
                                    .child(div().text_color(rgb(ui.muted)).child(count.to_string()))
                            }
                            Line::File(index) => {
                                let item = &repo.items[index];
                                let tone = match item.status {
                                    'A' | '?' => lane_color(2, ui),
                                    'D' | 'U' => ui.error,
                                    _ => ui.link,
                                };
                                let path = mark_directions(&item.path).into_owned();
                                let hint = if item.blocked {
                                    let advice = tr("Use Git in the terminal for this repository.");
                                    format!("{path}\n{advice}")
                                } else {
                                    path.clone()
                                };
                                let selected = source
                                    .selected
                                    .is(|(group, path)| *group == item.group && *path == item.path);
                                selectable(row, format!("{} {path}", item.status), selected, ui)
                                    .aria_position_in_set(index)
                                    .hover(move |s| s.bg(rgb(ui.hover)))
                                    .tooltip(tip(hint))
                                    .when(item.blocked, |row| {
                                        row.a11y_synthetic_children(|node| {
                                            node.parent_node().set_disabled();
                                        })
                                        .opacity(0.5)
                                    })
                                    .child(
                                        div().text_color(rgb(tone)).child(item.status.to_string()),
                                    )
                                    .child(div().min_w_0().flex_1().truncate().child(path))
                                    .when(!busy && !conflicts && !item.blocked, |row| {
                                        row.child(crate::button::out_of_reach(|| {
                                            stage_button(item, true, ui, cx)
                                        }))
                                    })
                                    .when(!busy && opens(item), |row| {
                                        let key = (item.group, item.path.clone());
                                        row.cursor_pointer().on_click(cx.listener(
                                            move |v, _, _, cx| {
                                                let source = v.git_panel.source.as_ref();
                                                if let Some(index) =
                                                    source.and_then(|s| s.find(&key))
                                                {
                                                    v.source_patch(index, false, cx);
                                                }
                                            },
                                        ))
                                    })
                            }
                        })
                    })
                    .collect()
            }),
        )
        .track_scroll(&source.scroll)
        .flex_1()
        .min_h_0();
        let mut footer = status_bar(ui, cx).text_color(rgb(ui.muted));
        if let Some(error) = &panel.failure {
            footer = footer.child(
                div()
                    .id("git-source-error")
                    .text_color(rgb(ui.error))
                    .truncate()
                    .tooltip(tip(error.clone()))
                    .child(crate::speech::news(error.clone())),
            );
        } else if busy {
            footer = footer.child(crate::speech::text(tr("Loading…")));
        } else if conflicts {
            footer = footer.child(crate::speech::text(tr(
                "Use Git in the terminal for this repository.",
            )));
        } else if source.committed {
            footer = footer.child(crate::speech::text(tr("Committed")));
        } else if repo.items.is_empty() {
            footer = footer.child(crate::speech::text(tr("Working tree clean")));
        } else {
            footer = footer.child(crate::speech::text(format!(
                "{} ({})",
                tr("File changes"),
                repo.items.len()
            )));
        }
        content
            .child(crate::speech::list(tr("Changes"), repo.items.len(), list))
            .children(crate::scrollbar::vertical(&source.scroll, cx))
            .child(footer)
    }
}

/// Whether an action would leave out or replace edits that are not saved. Looks at
/// the disk, so it runs in the background.
fn leaves_edits(repo: &Repo, action: &Action, edited: &[PathBuf]) -> bool {
    let concerns = |path: &Path| {
        let Ok(path) = path.strip_prefix(&repo.root) else {
            return false;
        };
        let named = |item: &Item| path == Path::new(&item.path);
        match action {
            Action::Switch(_) | Action::Create(_) => true,
            Action::Toggle(i) | Action::Hunk(i, _, _) => {
                repo.items[*i].group != Group::Staged && named(&repo.items[*i])
            }
            Action::Commit(_) => {
                let mut staged = repo.items.iter().filter(|i| i.group == Group::Staged);
                staged.any(named)
            }
        }
    };
    edited.iter().any(|path| {
        // The Editor keeps a path as it was opened, but Git names no links.
        concerns(path)
            || concerns(&files::canonicalize(path).unwrap_or_else(|_| files::resolve(path)))
    })
}

#[cfg(unix)]
#[test]
fn unsaved_edits_of_a_file_opened_through_a_link_stop_git() {
    let dir = tempfile::tempdir().unwrap();
    let place = files::canonicalize(dir.path()).unwrap();
    let (root, link) = (place.join("real/app"), place.join("link"));
    std::fs::create_dir_all(&root).unwrap();
    std::os::unix::fs::symlink(place.join("real"), &link).unwrap();
    data::tests::run_git(&root, &["init", "-q"]);
    for name in ["gone", "staged", "other"] {
        std::fs::write(root.join(name), "text").unwrap();
    }
    data::tests::run_git(&root, &["add", "gone", "staged"]);
    std::fs::remove_file(root.join("gone")).unwrap();
    let repo = Repo::load(&root).unwrap();
    let find = |name: &str| {
        let found = |item: &Item| item.path == name && item.group != Group::Staged;
        Action::Toggle(repo.items.iter().position(found).unwrap())
    };
    let commit = Action::Commit("text".into());
    for folder in [root.clone(), link.join("app")] {
        let stops = |action: &Action, name: &str| leaves_edits(&repo, action, &[folder.join(name)]);
        for name in ["gone", "staged"] {
            assert!(stops(&commit, name), "{name}");
        }
        assert!(stops(&find("gone"), "gone") && stops(&find("other"), "other"));
        assert!(!stops(&commit, "other") && !stops(&find("other"), "staged"));
        assert!(stops(&Action::Create("new".into()), "other"));
    }
    assert!(!leaves_edits(
        &repo,
        &Action::Create("new".into()),
        &[link.join("x")]
    ));
}

fn stage_button(item: &Item, enabled: bool, ui: UiColors, cx: &Context<Views>) -> Stateful<Div> {
    let key = (item.group, item.path.clone());
    let (label, icon) = if item.group == Group::Staged {
        ("Unstage file", crate::icon!("minus", 16.))
    } else {
        ("Stage file", crate::icon!("plus", 16.))
    };
    browser::tool(label, icon, ui)
        .when(!enabled, |s| crate::button::disabled(s).opacity(0.35))
        .when(enabled, |s| {
            // Unstage or another file takes its place.
            s.on_click(crate::button::once(cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                // The list can be newer than the picture under the pointer.
                let source = v.git_panel.source.as_ref();
                if let Some(index) = source.and_then(|source| source.index(&key)) {
                    v.toggle_file(index, cx);
                }
            })))
        })
}

#[test]
fn a_refresh_keeps_a_scrolled_list_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let run = data::git::git(root).args(args).output().unwrap();
        assert!(run.status.success(), "{run:?}");
    };
    git(&["init", "-q"]);
    for name in ["b", "c", "d", "e"] {
        std::fs::write(root.join(name), "text").unwrap();
    }
    let mut source = Source::default();
    source.install(Repo::load(root).unwrap());
    let scroll = source.scroll.clone();
    // Five rows of ten pixels.
    let rows = |count: usize| {
        scroll.0.borrow_mut().last_item_size = Some(gpui::ItemSize {
            item: size(px(100.), px(20.)),
            contents: size(px(100.), px(10. * count as f32)),
        });
    };
    let move_to = |y| {
        scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.), px(y)))
    };
    let at = || f32::from(scroll.0.borrow().base_handle.offset().y);
    rows(5);
    // Half of the row of "c" is above the pane.
    move_to(-25.);
    std::fs::write(root.join("a"), "text").unwrap();
    source.install(Repo::load(root).unwrap());
    assert_eq!(at(), -35.);
    rows(6);
    // Staging "c" moves it away, so "d" stays.
    git(&["add", "c"]);
    source.install(Repo::load(root).unwrap());
    assert_eq!(at(), -45.);
    // At the top, new files come into view.
    rows(7);
    move_to(0.);
    std::fs::write(root.join("0"), "text").unwrap();
    source.install(Repo::load(root).unwrap());
    assert_eq!(at(), 0.);
}

#[test]
fn a_refresh_keeps_the_selected_file_and_never_another() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let run = data::git::git(root).args(args).output().unwrap();
        assert!(run.status.success(), "{run:?}");
    };
    git(&["init", "-q"]);
    // An uppercase name and a folder sort by their bytes.
    for name in ["Z", "a", "a.b", "b"] {
        std::fs::write(root.join(name), "text").unwrap();
    }
    let mut source = Source::default();
    source.install(Repo::load(root).unwrap());
    let place = |source: &Source| source.place(&source.repo.as_ref().unwrap().items);
    assert_eq!(place(&source), None);
    source.select(2);
    git(&["add", "Z"]);
    source.install(Repo::load(root).unwrap());
    assert_eq!(place(&source), Some(Place::At(2)));
    // The same path in another group is another entry.
    git(&["add", "a.b"]);
    source.install(Repo::load(root).unwrap());
    assert_eq!(place(&source), Some(Place::Gone(3)));
    assert_eq!(source.repo.as_ref().unwrap().items[3].path, "b");
}
