//! Actions scoped to the displayed patch, branch tip or last committed file.
use super::*;
use data::git::source::blame;

pub(in crate::views::git) struct Attribution {
    pub(super) path: PathBuf,
    pub(super) data: Load<Blame>,
    pub(super) scroll: UniformListScrollHandle,
    /// The selected line, from 0, and its commit.
    pub(super) selected: Cursor<(usize, String)>,
}

impl Views {
    pub(in crate::views) fn hunk_button(
        &self,
        row: usize,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let (index, repo, _) = self.hunk(row).filter(|(_, _, first)| *first == row)?;
        let label = if repo.items[index].group == Group::Staged {
            "Unstage hunk"
        } else {
            "Stage hunk"
        };
        Some(
            crate::button::out_of_reach(|| button(ui, label, true))
                .h(crate::theme::pane_text(cx) + px(4.))
                .mr_2()
                .font(crate::fonts::Face::Pane.current(cx))
                .text_size(crate::theme::pane_text(cx))
                .map(|button| {
                    if self.git_panel.loading.is_some() {
                        return crate::button::disabled(button).opacity(0.5);
                    }
                    button.on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.toggle_hunk(row, cx);
                    }))
                }),
        )
    }

    /// The hunk with a row of the open patch, if it can be staged alone: the
    /// file, its repository and the first row.
    fn hunk(&self, row: usize) -> Option<(usize, &Repo, usize)> {
        let source = self.git_panel.source.as_ref()?;
        let first = source.hunks.as_ref()?.at(row)?;
        let repo = source.repo.as_deref()?;
        (!repo.conflicts()).then_some((source.patch?, repo, first))
    }

    /// The first row of the hunk with the selected line.
    pub(super) fn current_hunk(&self, page: &Preview) -> Option<usize> {
        let line = page.line.get()?.checked_sub(page.details_count())?;
        self.hunk(line).map(|(_, _, first)| first)
    }

    /// Whether Space would stage or unstage this row.
    pub(in crate::views) fn in_current_hunk(&self, row: usize, page: &Preview) -> bool {
        self.current_hunk(page)
            .is_some_and(|first| self.hunk(row).is_some_and(|hunk| hunk.2 == first))
    }

    pub(super) fn toggle_hunk(&mut self, row: usize, cx: &mut Context<Self>) {
        if self.git_panel.loading.is_some() {
            return;
        }
        let Some((index, _, first)) = self.hunk(row) else {
            return;
        };
        let source = self.git_panel.source.as_ref();
        let Some(hunks) = source.and_then(|source| source.hunks.clone()) else {
            return;
        };
        self.close_source_patch(cx);
        self.apply_git(Action::Hunk(index, hunks, first), cx);
    }

    /// Ask before switching to another branch.
    pub(super) fn choose_branch(&mut self, branch: Branch, w: &Window, cx: &mut Context<Self>) {
        let Some(source) = &mut self.git_panel.source else {
            return;
        };
        source.branch.set(branch.name.clone());
        let current = source
            .repo
            .as_ref()
            .is_some_and(|r| r.branch == branch.name);
        if !current {
            self.branch_dialog(Some(branch), w, cx);
        }
        cx.notify();
    }

    pub(super) fn open_branches(&mut self, cx: &mut Context<Self>) {
        let Some(source) = &mut self.git_panel.source else {
            return;
        };
        let Some(repo) = source.repo.clone() else {
            return;
        };
        if self.git_panel.loading.is_some() {
            return;
        }
        let job = cx.background_spawn(async move { repo.branches() });
        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                if let Some(source) = &mut v.git_panel.source {
                    source.branches = Some(match result {
                        Ok(branches) => Load::Ready(branches),
                        Err(error) => Load::Message(error),
                    });
                    cx.notify();
                }
            });
        });
        source.branches = Some(Load::Pending { _task: task });
        cx.notify();
    }

    fn branch_dialog(&self, branch: Option<Branch>, w: &Window, cx: &mut Context<Self>) {
        let Some(repo) = self.git_panel.source.as_ref().and_then(|s| s.repo.clone()) else {
            return;
        };
        let here = format!("{} · {}", display_path(&repo.root), repo.branch);
        let (title, detail, prompt) = if let Some(target) = &branch {
            (
                tr("Switch branch?"),
                format!("{here}\n{} · {}", target.name, &target.id[..8]),
                Prompt::Confirm {
                    action: tr("Switch branch"),
                    warning: None,
                },
            )
        } else {
            (
                tr("Create branch"),
                here,
                Prompt::Input {
                    action: tr("Create and switch"),
                    label: tr("Branch name"),
                    value: String::new(),
                    select: 0,
                },
            )
        };
        let view = cx.weak_entity();
        Dialog::open(title, detail, prompt, w, cx, move |input, _, _, cx| {
            view.update(cx, |v, cx| {
                let current = v.git_panel.source.as_ref().and_then(|s| s.repo.as_ref());
                if !current.is_some_and(|r| Arc::ptr_eq(r, &repo)) || v.git_panel.loading.is_some()
                {
                    anyhow::bail!(
                        "{}",
                        tr("The repository changed. Refresh and review your changes.")
                    );
                }
                let action = match &branch {
                    Some(branch) => Action::Switch(branch.clone()),
                    None => Action::Create(input.unwrap_or_default()),
                };
                v.close_source_patch(cx);
                v.apply_git(action, cx);
                Ok(Outcome::Done)
            })?
        });
    }

    pub(super) fn branch_page(
        &self,
        branches: &Load<Vec<Branch>>,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        let pane = div().flex_1().min_h_0().flex().flex_col();
        let branches = match branches {
            Load::Ready(items) => items,
            Load::Message(error) => return pane.child(notice(ui, error)),
            Load::Pending { .. } => return pane.child(note(ui, tr("Loading…"))),
        };
        let source = self.git_panel.source.as_ref().unwrap();
        let list = uniform_list(
            "git-branches",
            branches.len(),
            cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
                let Some(source) = &v.git_panel.source else {
                    return Vec::new();
                };
                let Some(Load::Ready(branches)) = &source.branches else {
                    return Vec::new();
                };
                let repo = source.repo.as_ref().unwrap();
                range
                    .map(|index| {
                        let branch = branches[index].clone();
                        let active = branch.name == repo.branch;
                        let selected = source.branch.is(|name| *name == branch.name);
                        let row = div().id(("git-branch", index));
                        selectable(row, branch.name.clone(), selected, ui)
                            .aria_position_in_set(index)
                            .when(active, |row| row.aria_toggled(gpui::Toggled::True))
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .when(active, |row| {
                                row.bg(rgb(ui.selected)).text_color(rgb(ui.link))
                            })
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .child(branch.name.clone()),
                            )
                            .child(
                                div()
                                    .text_color(rgb(ui.muted))
                                    .child(branch.id[..8].to_owned()),
                            )
                            .when(!active, |row| {
                                row.cursor_pointer()
                                    .hover(move |s| s.bg(rgb(ui.hover)))
                                    .tooltip(tip(format!(
                                        "{} · {}",
                                        tr("Switch branch"),
                                        branch.name
                                    )))
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        v.choose_branch(branch.clone(), w, cx)
                                    }))
                            })
                    })
                    .collect()
            }),
        )
        .track_scroll(&source.scroll)
        .flex_1()
        .min_h_0();
        pane.child(
            strip(ui, cx)
                .py_1()
                .child(div().flex_1().child(tr("Branches")))
                .child(
                    button(ui, "Create branch", true)
                        .on_click(cx.listener(|v, _, w, cx| v.branch_dialog(None, w, cx))),
                ),
        )
        .child(crate::speech::list(tr("Branches"), branches.len(), list))
        .children(crate::scrollbar::vertical(&source.scroll, cx))
    }

    pub(in crate::views::git) fn show_blame(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        // Loading the same file again keeps the line.
        let before = self.git_panel.blame.take();
        let selected = before.filter(|blame| blame.path == path);
        let selected = selected.map_or_else(Default::default, |blame| blame.selected);
        self.git_panel.clear();
        self.file_scope = false;
        self.git = Mode::History;
        self.page = Some(Load::Message(String::new()));
        let root = self.root.clone();
        let file = path.clone();
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job =
            cx.background_spawn(async move { process::cancelable(flag, || blame(&root, &file)) });
        let task = cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                if let Some(blame) = &mut v.git_panel.blame {
                    blame.data = match result {
                        Ok(data) => Load::Ready(data),
                        Err(error) => Load::Message(error),
                    };
                    cx.notify();
                }
            });
        });
        self.git_panel.blame = Some(Box::new(Attribution {
            path,
            data: Load::Pending { _task: task },
            scroll: UniformListScrollHandle::new(),
            selected,
        }));
        cx.notify();
    }

    pub(in crate::views::git) fn blame_bar(
        &self,
        bar: Div,
        blame: &Attribution,
        ui: UiColors,
    ) -> Div {
        let file = &blame.path;
        bar.child(button(ui, "Blame", true).aria_toggled(true.into()))
            .child(
                div()
                    .id("blame-path")
                    .max_w(px(180.))
                    .truncate()
                    .tooltip(tip(display_path(file)))
                    .text_color(rgb(ui.muted))
                    .child(format!("HEAD · {}", filename(file))),
            )
    }

    pub(super) fn blame_page(&self, blame: &Attribution, ui: UiColors, cx: &Context<Self>) -> Div {
        let pane = div().flex_1().min_h_0().flex().flex_col();
        let data = match &blame.data {
            Load::Ready(data) if data.lines.is_empty() => {
                return pane.child(note(ui, tr("No committed lines for this file.")));
            }
            Load::Ready(data) => data,
            Load::Message(error) => return pane.child(notice(ui, error)),
            Load::Pending { .. } => return pane.child(note(ui, tr("Loading…"))),
        };
        let list = uniform_list(
            "git-blame",
            data.lines.len(),
            cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
                let Some(blame) = &v.git_panel.blame else {
                    return Vec::new();
                };
                let Load::Ready(data) = &blame.data else {
                    return Vec::new();
                };
                range
                    .map(|index| {
                        let (hash, text) = &data.lines[index];
                        let id = hash.clone();
                        let (by, summary) = data.commits.get(hash).cloned().unwrap_or_default();
                        let selected = blame
                            .selected
                            .is(|(line, commit)| *line == index && commit == hash);
                        let row = div().id(("blame", index));
                        let name = format!("{} {by}: {text}", index + 1);
                        selectable(row, name, selected, ui)
                            .aria_position_in_set(index)
                            .w_full()
                            .flex()
                            .items_center()
                            .px_2()
                            .gap_2()
                            .py(px(2.))
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(ui.hover)))
                            .tooltip(tip(format!("{by} · {id}\n{summary}\n{text}")))
                            .child(div().text_color(rgb(ui.link)).child(id[..8].to_owned()))
                            .child(
                                div()
                                    .w(px(108.))
                                    .truncate()
                                    .text_color(rgb(ui.muted))
                                    .child(by),
                            )
                            .child(
                                div()
                                    .w(px(42.))
                                    .text_right()
                                    .text_color(rgb(ui.muted))
                                    .child((index + 1).to_string()),
                            )
                            .child(div().flex_1().min_w_0().truncate().child(text.clone()))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.change_git_view(Mode::Commit(id.clone()), cx)
                            }))
                    })
                    .collect()
            }),
        )
        .track_scroll(&blame.scroll)
        .flex_1()
        .min_h_0()
        .font(crate::fonts::Face::Editor.current(cx));
        pane.child(crate::speech::list(tr("Blame"), data.lines.len(), list))
            .children(crate::scrollbar::vertical(&blame.scroll, cx))
            .when(data.truncated, |p| {
                p.child(
                    status_bar(ui, cx)
                        .text_color(rgb(ui.warning))
                        .child(crate::speech::text(tr("Partial preview  ·  "))),
                )
            })
    }
}
