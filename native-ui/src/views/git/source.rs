//! Single-file staging and index-only commits alongside the existing patch viewer.
mod control;
mod tools;
use super::*;
use crate::{
    chat_view::Draft,
    tabs::dialog::{Dialog, Outcome, Prompt},
};
pub(crate) use control::GitTarget;
pub(in crate::views) use control::repository;
use data::git::source::{Action, Branch, Group, Hunks, Repo};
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
    committed: bool,
    writing: bool,
    stale: bool,
}

#[derive(Clone, Copy)]
enum Line {
    Header(Group, usize),
    File(usize),
}

impl Source {
    fn install(&mut self, repo: Repo) {
        self.rows.clear();
        let mut start = 0;
        for files in repo.items.chunk_by(|a, b| a.group == b.group) {
            self.rows.push(Line::Header(files[0].group, files.len()));
            self.rows
                .extend((start..start + files.len()).map(Line::File));
            start += files.len();
        }
        self.repo = Some(Arc::new(repo));
    }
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
    }

    pub(in crate::views) fn message_focused(&self, w: &Window, cx: &App) -> bool {
        let draft = self.git_panel.draft.as_ref();
        self.git_panel.source_open()
            && draft.is_some_and(|draft| draft.read(cx).focus.is_focused(w))
    }

    /// The commit message that somebody wrote and has not used.
    pub(crate) fn commit_message(&self, cx: &App) -> Option<String> {
        let text = self.git_panel.draft.as_ref()?.read(cx).text();
        (!text.trim().is_empty()).then(|| text.to_owned())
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
                let mut field = Draft::pane_field(tr("Commit message"), cx);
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
        if let Some(source) = &mut self.git_panel.source
            && (source.patch.is_some() || source.branches.is_some())
        {
            source.stale = true;
            return;
        }
        self.refresh_git_source(cx);
    }

    pub(crate) fn refresh_git_source(&mut self, cx: &mut Context<Self>) {
        if !self.git_panel.source_open() || self.git_panel.loading.is_some() {
            return;
        }
        if let Some(blame) = &self.git_panel.blame {
            self.show_blame(blame.path.clone(), cx);
            return;
        }
        self.recheck_place();
        self.close_source_patch(cx);
        if let Some(source) = &mut self.git_panel.source {
            source.stale = false;
        }
        let root = self.root.clone();
        let job = cx.background_spawn(async move { Repo::load(&root) });
        self.git_panel.failure = None;
        self.git_panel.loading = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.git_panel.loading = None;
                if v.git_panel.source.is_none() {
                    return;
                }
                if let Ok(repo) = &result {
                    v.show_repository(&repo.root, cx);
                    v.set_head(repo.branch.clone(), cx);
                }
                let source = v.git_panel.source.as_mut().unwrap();
                match result {
                    Ok(repo) => source.install(repo),
                    Err(error) => {
                        source.repo = None;
                        v.git_panel.failure = Some(error);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn source_patch(&mut self, index: usize, cx: &mut Context<Self>) {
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
                        v.git_panel.source.as_mut().unwrap().hunks = hunks.map(Arc::new);
                        Load::Ready(Page::Preview(Box::new(Preview {
                            details: Default::default(),
                            widest: widest_row(&doc.rows),
                            doc,
                            scroll: UniformListScrollHandle::new(),
                            copied: None,
                        })))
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
                    if !current.is_some_and(|current| Arc::ptr_eq(current, &repo)) {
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
        if editor_views(cx).iter().any(|editor| {
            editor.read(cx).dirty_documents(cx).any(|(path, _)| {
                let Ok(path) = path.strip_prefix(&repo.root) else {
                    return false;
                };
                match action {
                    Action::Switch(_) | Action::Create(_) => true,
                    Action::Toggle(i) | Action::Hunk(i, _, _) => {
                        repo.items[i].group != Group::Staged
                            && path == Path::new(&repo.items[i].path)
                    }
                    Action::Commit(_) => repo
                        .items
                        .iter()
                        .any(|i| i.group == Group::Staged && path == Path::new(&i.path)),
                }
            })
        }) {
            panel.failure = Some(tr("Save or discard your edits first.").into());
            cx.notify();
            return;
        }
        source.writing = true;
        let root = repo.root.clone();
        let job = cx.background_spawn(async move { (repo.apply(&action), action) });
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
                                        v.refresh_git_source(cx);
                                    } else if v.visible {
                                        v.git_panel.clear();
                                        v.refresh(cx);
                                    }
                                });
                            }
                        }
                    }
                    Err(error) => panel.failure = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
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
        .child(self.git_location(ui, cx))
        .when_some(source.patch, |bar, index| {
            let repo = source.repo.as_ref().unwrap();
            if repo
                .items
                .first()
                .is_some_and(|item| item.group != Group::Conflicts)
                && matches!(self.page.as_ref(), Some(Load::Ready(_)))
            {
                bar.child(stage_button(index, repo.items[index].group, ui, cx))
            } else {
                bar
            }
        })
        .child(
            button(ui, "Refresh", false)
                .on_click(cx.listener(|v, _, _, cx| v.refresh_git_source(cx))),
        )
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
        let conflicts = repo
            .items
            .first()
            .is_some_and(|i| i.group == Group::Conflicts);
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
                        .when(!can_commit, |button| button.opacity(0.5).cursor_default())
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
                        let row = div()
                            .id(("git-status", index))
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
                                row.bg(rgb(ui.panel))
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
                                row.hover(move |s| s.bg(rgb(ui.hover)))
                                    .tooltip(tip(hint))
                                    .when(item.blocked, |row| row.opacity(0.5))
                                    .child(
                                        div().text_color(rgb(tone)).child(item.status.to_string()),
                                    )
                                    .child(div().min_w_0().flex_1().truncate().child(path))
                                    .when(!busy && !conflicts && !item.blocked, |row| {
                                        row.child(crate::button::out_of_reach(|| {
                                            stage_button(index, item.group, ui, cx)
                                        }))
                                    })
                                    .when(
                                        !busy && !item.blocked && item.group != Group::Conflicts,
                                        |row| {
                                            row.cursor_pointer().on_click(cx.listener(
                                                move |v, _, _, cx| v.source_patch(index, cx),
                                            ))
                                        },
                                    )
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
                    .child(error.clone()),
            );
        } else if busy {
            footer = footer.child(tr("Loading…"));
        } else if conflicts {
            footer = footer.child(tr("Use Git in the terminal for this repository."));
        } else if source.committed {
            footer = footer.child(tr("Committed"));
        } else if repo.items.is_empty() {
            footer = footer.child(tr("Working tree clean"));
        } else {
            footer = footer.child(format!("{} ({})", tr("File changes"), repo.items.len()));
        }
        content
            .child(list)
            .children(crate::scrollbar::vertical(&source.scroll, cx))
            .child(footer)
    }
}

fn stage_button(index: usize, group: Group, ui: UiColors, cx: &Context<Views>) -> Stateful<Div> {
    let action = if group == Group::Staged {
        browser::tool("Unstage file", crate::icon!("minus", 16.), ui)
    } else {
        browser::tool("Stage file", crate::icon!("plus", 16.), ui)
    };
    action.on_click(cx.listener(move |v, _, _, cx| {
        cx.stop_propagation();
        v.close_source_patch(cx);
        v.apply_git(Action::Toggle(index), cx);
    }))
}
