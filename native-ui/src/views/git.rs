//! History, commit patches and working changes share a dock and a path selection.
use super::*;

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Mode {
    History,
    Commit(String),
    Worktree,
}

impl Mode {
    pub(super) fn view(&self) -> View {
        match self {
            Self::History => View::History,
            Self::Commit(id) => View::Diff(Some(id.clone())),
            Self::Worktree => View::Diff(None),
        }
    }
}

impl Views {
    pub(super) fn reset_git(&mut self) {
        if matches!(self.git, Mode::Commit(_)) {
            self.git = Mode::History;
        }
        self.pages.remove(&Kind::Git);
    }

    pub(super) fn git_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let mut modes = div().flex().gap_1();
        for (label, mode) in [("History", Mode::History), ("Worktree", Mode::Worktree)] {
            modes = modes.child(button(ui, label, self.git == mode).on_click(cx.listener(
                move |views, _, _, cx| {
                    views.git = mode.clone();
                    views.refresh(Kind::Git, cx);
                },
            )));
        }

        let mut scope = div().flex().gap_1().pl_2();
        for (label, file) in [("Project", false), ("File", true)] {
            if !file || self.file.is_some() {
                scope = scope.child(button(ui, label, self.file_scope == file).on_click(
                    cx.listener(move |views, _, _, cx| {
                        if views.file_scope != file {
                            views.file_scope = file;
                            views.refresh(Kind::Git, cx);
                        }
                    }),
                ));
            }
        }

        let path = self
            .file
            .as_ref()
            .filter(|_| self.file_scope)
            .unwrap_or(&self.root);
        let mut bar = strip(ui, cx)
            .flex_wrap()
            .py(px(6.))
            .border_b_1()
            .child(modes)
            .child(scope);
        if let Mode::Commit(id) = &self.git {
            bar = bar.child(
                div()
                    .id("git-commit")
                    .flex_none()
                    .px_1()
                    .tooltip(tip(id.clone()))
                    .font(crate::fonts::Face::Terminal.current(cx))
                    .text_size(crate::theme::terminal_text(cx))
                    .line_height(crate::theme::terminal_text(cx) + px(5.))
                    .text_color(rgb(ui.link))
                    .child(id[..8].to_owned()),
            );
        }
        bar.child(
            div()
                .id("git-scope")
                .flex_1()
                .min_w_0()
                .px_1()
                .truncate()
                .text_color(rgb(ui.muted))
                .tooltip(tip(display_path(path)))
                .child(filename(path)),
        )
        .child(
            button(ui, "Refresh", false)
                .on_click(cx.listener(|views, _, _, cx| views.refresh(Kind::Git, cx))),
        )
    }

    pub(super) fn commit_row(
        &self,
        item: Stateful<Div>,
        row: &Row,
        commit: &str,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let commit = commit.to_owned();
        let metadata = StyledText::new(row.metadata.clone())
            .with_highlights([(0..8, Hsla::from(rgb(ui.link)).into())]);
        item.tooltip(tip(row.text.clone()))
            .h(
                (crate::theme::pane_text(cx) + crate::theme::terminal_text(cx) + px(14.))
                    .max(px(52.)),
            )
            .w_full()
            .flex_col()
            .justify_center()
            .px_3()
            .border_b_1()
            .border_color(rgb(ui.border))
            .hover(move |s| s.bg(rgb(ui.hover)))
            .child(
                div()
                    .truncate()
                    .text_size(crate::theme::pane_text(cx))
                    .child(row.text.clone()),
            )
            .child(
                div()
                    .truncate()
                    .font(crate::fonts::Face::Terminal.current(cx))
                    .text_size(crate::theme::terminal_text(cx))
                    .line_height(crate::theme::terminal_text(cx) + px(5.))
                    .text_color(rgb(ui.muted))
                    .child(metadata),
            )
            .on_click(cx.listener(move |views, _, _, cx| {
                views.git = Mode::Commit(commit.clone());
                views.refresh(Kind::Git, cx);
            }))
    }
}
