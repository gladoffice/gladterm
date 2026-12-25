//! Actions scoped to the displayed patch, branch tip or last committed file.
use super::*;
use data::git::source::{Blame, blame};

pub(in crate::views::git) struct Attribution {
    pub(super) path: PathBuf,
    pub(super) data: Load<Blame>,
    scroll: UniformListScrollHandle,
}

impl Views {
    pub(in crate::views) fn hunk_button(
        &self,
        row: usize,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let source = self.git_panel.source.as_ref()?;
        let hunks = source.hunks.as_ref()?.clone();
        let index = source.patch?;
        let repo = source.repo.as_ref()?;
        if !hunks.contains(row) || repo.items.first()?.group == Group::Conflicts {
            return None;
        }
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
                .on_click(cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    v.close_source_patch(cx);
                    v.apply_git(Action::Hunk(index, hunks.clone(), row), cx);
                })),
        )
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
            Load::Message(error) => return pane.child(note(ui, error)),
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
                        div()
                            .id(("git-branch", index))
                            .role(gpui::Role::ListItem)
                            .aria_label(branch.name.clone())
                            .aria_selected(active)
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
                                        v.branch_dialog(Some(branch.clone()), w, cx)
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
        .child(list)
        .children(crate::scrollbar::vertical(&source.scroll, cx))
    }

    pub(in crate::views::git) fn show_blame(&mut self, path: PathBuf, cx: &mut Context<Self>) {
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
        }));
        cx.notify();
    }

    pub(in crate::views::git) fn blame_bar(
        &self,
        bar: Div,
        blame: &Attribution,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        let file = blame.path.clone();
        bar.child(button(ui, "Blame", true))
            .child(
                div()
                    .id("blame-path")
                    .max_w(px(180.))
                    .truncate()
                    .tooltip(tip(display_path(&file)))
                    .text_color(rgb(ui.muted))
                    .child(format!("HEAD · {}", filename(&file))),
            )
            .child(self.git_location(ui, cx))
            .child(
                button(ui, "Refresh", false)
                    .on_click(cx.listener(move |v, _, _, cx| v.show_blame(file.clone(), cx))),
            )
    }

    pub(super) fn blame_page(&self, blame: &Attribution, ui: UiColors, cx: &Context<Self>) -> Div {
        let pane = div().flex_1().min_h_0().flex().flex_col();
        let data = match &blame.data {
            Load::Ready(data) if data.lines.is_empty() => {
                return pane.child(note(ui, tr("No committed lines for this file.")));
            }
            Load::Ready(data) => data,
            Load::Message(error) => return pane.child(note(ui, error)),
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
                        div()
                            .id(("blame", index))
                            .role(gpui::Role::ListItem)
                            .aria_label(format!("{} {by}: {text}", index + 1))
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
        pane.child(list)
            .children(crate::scrollbar::vertical(&blame.scroll, cx))
            .when(data.truncated, |p| {
                p.child(
                    status_bar(ui, cx)
                        .text_color(rgb(ui.warning))
                        .child(tr("Partial preview  ·  ")),
                )
            })
    }
}
