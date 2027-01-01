//! History, commit patches and working changes share a dock and a path selection.
mod cursor;
mod follow;
mod source;
pub(super) use cursor::Cursor;
pub(crate) use source::GitTarget;
pub(super) use source::repository;

use super::*;
use crate::speech::Spoken;
use data::git::{self as log, History, Node, Patch};
use gpui::{Bounds, PathBuilder, ScrollStrategy, canvas, fill, point, size};

#[derive(Default)]
pub(super) struct Panel {
    source: Option<Box<source::Source>>,
    blame: Option<Box<source::Attribution>>,
    draft: Option<gpui::Entity<crate::chat_view::Draft>>,
    back: Option<Box<Preview>>,
    /// The commit that was selected last in the history.
    selected: Cursor<String>,
    loading: Option<Task<()>>,
    follower: Option<super::follow::Follower>,
    failure: Option<String>,
    pub(super) files: bool,
    pub(super) split: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Mode {
    History,
    Commit(String),
    /// Two commits, the older one first.
    Compare(String, String),
    Worktree,
}

impl Mode {
    pub(super) fn view(&self) -> View {
        match self {
            Self::History => View::History,
            Self::Commit(id) => View::Diff(Some(id.clone())),
            Self::Compare(from, to) => View::Compare(from.clone(), to.clone()),
            Self::Worktree => View::Diff(None),
        }
    }
}

impl Panel {
    pub(super) fn source_open(&self) -> bool {
        self.source.is_some() || self.blame.is_some()
    }

    /// A failed page of the history stays for the way back, but other views work.
    fn shown_failure(&self, mode: &Mode) -> Option<&String> {
        let history = *mode == Mode::History && self.blame.is_none();
        self.failure
            .as_ref()
            .filter(|_| history || self.source.is_some())
    }

    pub(super) fn clear(&mut self) {
        *self = Self {
            draft: self.draft.take(),
            selected: std::mem::take(&mut self.selected),
            follower: self.follower.take(),
            ..Default::default()
        };
    }

    /// Whether the files of a patch cover it, or there is only its message.
    pub(super) fn lists_files(&self, doc: &Document) -> bool {
        let message = |patch: &Patch| !patch.message.is_empty();
        self.files || doc.rows.is_empty() && doc.patch.as_deref().is_some_and(message)
    }
}

#[test]
fn a_failed_page_of_the_history_is_no_error_of_another_view() {
    let mut panel = Panel {
        failure: Some("late".into()),
        ..Default::default()
    };
    assert!(panel.shown_failure(&Mode::Worktree).is_none());
    assert!(panel.shown_failure(&Mode::Commit("id".into())).is_none());
    assert!(panel.shown_failure(&Mode::History).is_some());
    // Staging can fail in Source Control, whatever it covers.
    panel.source = Some(Default::default());
    assert!(panel.shown_failure(&Mode::Worktree).is_some());
}

/// A row that the keyboard can select, with what a screen reader says.
pub(super) fn selectable(
    row: Stateful<Div>,
    name: impl Into<gpui::SharedString>,
    selected: bool,
    ui: UiColors,
) -> Stateful<Div> {
    row.role(gpui::Role::ListItem)
        .aria_label(name)
        .aria_selected(selected)
        .when(selected, |row| {
            row.aria_active_descendant()
                .bg(rgb(ui.selected))
                .child(explorer::selection_bar(ui))
        })
}

pub(super) fn row_height(font: f32) -> f32 {
    (font + 6.).max(21.)
}

const ADDED: Color = Color(0x3fb950);
const REMOVED: Color = Color(0xf85149);

/// The background of an added or removed line in a patch on this one.
pub(super) fn line_background(text: &str, base: Color) -> Option<u32> {
    let (light, tint) = if text.starts_with('+') && !text.starts_with("+++") {
        (0xe0f6ea, ADDED)
    } else if text.starts_with('-') && !text.starts_with("---") {
        (0xffe6eb, REMOVED)
    } else {
        return None;
    };
    Some(if base.is_light() {
        light
    } else {
        base.mix(tint, 20).0
    })
}

/// The background of the characters that differ within a line.
pub(super) fn changed_background(text: &str, base: Color) -> u32 {
    let (light, tint) = if text.starts_with('+') {
        (0xb9e8ca, ADDED)
    } else {
        (0xffc7cf, REMOVED)
    };
    if base.is_light() {
        light
    } else {
        base.mix(tint, 40).0
    }
}

impl Views {
    pub(super) fn reset_git(&mut self) {
        if matches!(self.git, Mode::Commit(_) | Mode::Compare(..)) {
            self.git = Mode::History;
        }
        self.page = None;
        self.git_panel.clear();
    }

    pub(super) fn git_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let source = self.git_panel.source_open();
        // The space between the groups belongs to the first one. The second can
        // start a row of its own.
        let mut modes = div().flex().gap_1().when(!source, |modes| modes.pr_2());
        for (label, hint, mode) in [
            (
                "History",
                tr("Commits of this repository, newest first"),
                Mode::History,
            ),
            (
                "Worktree",
                tr("Changes to tracked files since the last commit"),
                Mode::Worktree,
            ),
        ] {
            let active = !source && self.git == mode;
            modes = modes.child(
                hinted(ui, label, hint, active)
                    .aria_toggled(active.into())
                    .on_click(cx.listener(move |views, _, _, cx| {
                        views.change_git_view(mode.clone(), cx);
                    })),
            );
        }

        let mut scope = div().flex().gap_1();
        let selected = self.file.as_ref().filter(|p| p.starts_with(&self.root));
        for (label, file, path) in [
            ("Project", false, Some(&self.root)),
            ("File", true, selected),
        ] {
            if let Some(path) = path {
                let active = self.file_scope == file;
                scope = scope.child(
                    hinted(ui, label, &display_path(path), active)
                        .aria_toggled(active.into())
                        .on_click(cx.listener(move |views, _, _, cx| {
                            if views.file_scope != file {
                                views.file_scope = file;
                                views.git_panel.clear();
                                views.refresh(cx);
                            }
                        })),
                );
            }
        }

        let mut bar = strip(ui, cx)
            .flex_wrap()
            .py_1()
            .min_h(px(36.))
            .child(modes)
            .when(!source, |bar| bar.child(scope))
            .child(
                hinted(
                    ui,
                    "Source Control",
                    tr("Stage files, commit and switch branches"),
                    source,
                )
                .aria_toggled(source.into())
                .on_click(cx.listener(|views, _, _, cx| {
                    views.open_source(cx);
                })),
            );
        if let Some(blame) = &self.git_panel.blame {
            return self.blame_bar(bar, blame, ui);
        }
        if let Some(file) = self
            .file
            .clone()
            .filter(|p| !source && p.starts_with(&self.root))
        {
            bar = bar.child(
                button(ui, "Blame", false)
                    .aria_toggled(false.into())
                    .on_click(cx.listener(move |v, _, _, cx| v.show_blame(file.clone(), cx))),
            );
        }
        if source {
            return self.source_bar(bar, ui, cx);
        }
        if let Mode::Commit(id) = &self.git {
            let hash = id.clone();
            bar = bar.child(
                crate::button::reach(div().id("git-commit"))
                    .role(gpui::Role::Button)
                    .aria_label(format!("{} · {id}", tr("Copy")))
                    .flex_none()
                    .px_1()
                    .tooltip(tip(format!("{}  ·  {}", tr("Copy"), id)))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(hash.clone()))
                    })
                    .font(crate::fonts::Face::Terminal.current(cx))
                    .text_size(crate::theme::terminal_text(cx))
                    .line_height(crate::theme::terminal_text(cx) + px(5.))
                    .text_color(rgb(ui.link))
                    .child(id[..8].to_owned()),
            );
        }
        if let Mode::Compare(from, to) = &self.git {
            bar = bar.child(
                div()
                    .id("git-versions")
                    .spoken(format!("{from} {to}"))
                    .flex_none()
                    .px_1()
                    .tooltip(tip(format!("{from}\n{to}")))
                    .font(crate::fonts::Face::Terminal.current(cx))
                    .text_size(crate::theme::terminal_text(cx))
                    .text_color(rgb(ui.link))
                    .child(format!("{}..{}", &from[..8], &to[..8])),
            );
        }
        bar.when_some(
            self.file.as_ref().filter(|_| self.file_scope),
            |bar, path| {
                bar.child(
                    div()
                        .max_w(px(126.))
                        .truncate()
                        .text_color(rgb(ui.muted))
                        .child(filename(path)),
                )
            },
        )
    }

    fn change_git_view(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.git_panel.source_open() {
            if self.git_panel.loading.is_some() {
                return;
            }
            self.git_panel.clear();
            self.git = mode;
            self.refresh(cx);
            return;
        }
        self.git_panel.loading = None;
        self.git_panel.files = false;
        if self.git == Mode::History
            && mode != Mode::History
            && let Some(Load::Ready(Page::Preview(page))) = self.page.take()
        {
            self.git_panel.back = Some(page);
        }
        self.git = mode;
        if self.git == Mode::History {
            if let Some(page) = self.git_panel.back.take() {
                self.page = Some(Load::Ready(Page::Preview(page)));
                cx.notify();
                return;
            }
            self.git_panel.clear();
        }
        self.refresh(cx);
    }

    fn extend_history(&mut self, cursor: log::Cursor, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let file = self.file.clone().filter(|_| self.file_scope);
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || log::next_page(&root, file.as_deref(), cursor))
        });
        self.git_panel.loading = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let result = job.await;
            let _ = this.update(cx, |views, cx| {
                views.git_panel.loading = None;
                if let Some(Load::Ready(Page::Preview(page))) = views.page.as_mut()
                    && let Some(history) = &mut page.doc.history
                {
                    match result {
                        Ok(next) => {
                            let next_graph = next.history.expect("Git history has graph rows");
                            history.next = next_graph.next;
                            history.columns = history.columns.max(next_graph.columns);
                            history.graph.extend(next_graph.graph);
                            page.doc.rows.extend(next.rows);
                            page.doc.truncated |= next.truncated;
                        }
                        Err(error) => {
                            history.next = None;
                            views.git_panel.failure = Some(error);
                        }
                    }
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn history_list(
        &self,
        pane: Div,
        page: &Preview,
        history: &History,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        if page.doc.rows.is_empty() {
            return pane.child(note(ui, tr("No commits for this selection.")));
        }
        let count = page.doc.rows.len();
        let list = uniform_list(
            "git-log",
            count,
            cx.processor(move |views, range: std::ops::Range<usize>, _, cx| {
                let Some(Load::Ready(Page::Preview(page))) = views.page.as_ref() else {
                    return Vec::new();
                };
                let Some(history) = &page.doc.history else {
                    return Vec::new();
                };
                let near_end = range.end.saturating_add(12) >= count;
                let rows = range
                    .map(|index| views.commit_row(index, &page.doc.rows[index], history, ui, cx))
                    .collect();
                if near_end
                    && views.git_panel.loading.is_none()
                    && let Some(cursor) = &history.next
                {
                    views.extend_history(cursor.clone(), cx);
                }
                rows
            }),
        )
        .track_scroll(&page.scroll)
        .flex_1()
        .min_h_0();
        let mut footer = status_bar(ui, cx).text_color(rgb(ui.muted));
        if let Some(error) = &self.git_panel.failure {
            footer = footer
                .child(
                    button(ui, "Refresh", false).on_click(cx.listener(|views, _, _, cx| {
                        views.change_git_view(Mode::History, cx);
                    })),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(rgb(ui.warning))
                        .child(crate::speech::news(error.clone())),
                );
        } else {
            let hint = if self.git_panel.loading.is_some() {
                tr("Loading…")
            } else {
                tr("Select a commit for its diff")
            };
            footer =
                footer
                    .child(div().flex_1().truncate().child(hint))
                    .child(crate::speech::text(format!(
                        "{count}{}",
                        if history.next.is_some() { "+" } else { "" }
                    )));
        }
        pane.child(crate::speech::list(tr("History"), count, list))
            .children(crate::scrollbar::vertical(&page.scroll, cx))
            .child(footer)
    }

    fn commit_row(
        &self,
        index: usize,
        row: &Row,
        history: &History,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let commit = row
            .commit
            .clone()
            .expect("Git history contains commit hashes");
        let node = &history.graph[index];
        let badge = reference(&node.refs);
        let metadata = StyledText::new(row.metadata.clone())
            .with_highlights([(0..8, Hsla::from(rgb(ui.link)).into())]);
        let mut subject = div().flex().min_w_0().items_center().gap_1();
        if let Some((label, color)) = badge {
            let tint = lane_color(color, ui);
            subject = subject.child(
                div()
                    .max_w(gpui::relative(0.42))
                    .rounded_sm()
                    .px_1()
                    .truncate()
                    .bg(rgb(Color(ui.field).mix(Color(tint), 14).0))
                    .text_color(rgb(tint))
                    .child(label),
            );
        }
        let height = (2. * crate::theme::pane_text(cx) + px(14.)).max(px(52.));
        let tip_text = format!("{}\n{}\n{}", row.text, row.metadata, node.refs)
            .trim_end()
            .to_owned();
        let selected = self.git_panel.selected.is(|id| *id == commit);
        let item = div().id(("git-history", index));
        selectable(item, row.text.clone(), selected, ui)
            .aria_position_in_set(index)
            .aria_description(row.metadata.clone())
            .flex()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .tooltip(tip(tip_text))
            .h(height)
            .w_full()
            .items_center()
            .pr_3()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .child(graph(node, history.columns, ui))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .h_full()
                    .border_b_1()
                    .border_color(rgb(ui.border))
                    .child(
                        subject.child(div().flex_1().min_w_0().truncate().child(row.text.clone())),
                    )
                    .child(div().truncate().text_color(rgb(ui.muted)).child(metadata)),
            )
            .on_click(cx.listener(move |views, _, _, cx| views.open_commit(commit.clone(), cx)))
    }

    fn open_commit(&mut self, id: String, cx: &mut Context<Self>) {
        self.git_panel.selected.set(id.clone());
        self.change_git_view(Mode::Commit(id), cx);
    }

    pub(super) fn split_patch(
        &self,
        patch: &Patch,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> gpui::UniformList {
        use self::log::SplitLine;
        uniform_list(
            "git-split",
            patch.split.len(),
            cx.processor(move |views, range: std::ops::Range<usize>, w, cx| {
                let reading = w.is_a11y_active();
                let Some(Load::Ready(Page::Preview(page))) = views.page.as_ref() else {
                    return Vec::new();
                };
                let Some(patch) = &page.doc.patch else {
                    return Vec::new();
                };
                let line = |index| views.page_row(index, page, reading, ui, cx);
                range
                    .map(|index| {
                        let item = div().id(("git-pair", index)).flex().w_full();
                        match patch.split[index] {
                            SplitLine::Header(i) => item.child(line(i)),
                            SplitLine::Sides(pair) => {
                                item.children(pair.into_iter().enumerate().map(|(side, source)| {
                                    div()
                                        .id(("side", side))
                                        .min_w_0()
                                        .flex_1()
                                        .overflow_hidden()
                                        .when(side == 0, |s| {
                                            s.border_r_1().border_color(rgb(ui.border))
                                        })
                                        .children(source.map(line))
                                }))
                            }
                        }
                    })
                    .collect()
            }),
        )
    }

    pub(super) fn diff_toggle(&self, ui: UiColors, cx: &Context<Self>) -> impl IntoElement + use<> {
        let toggle = if self.git_panel.split {
            browser::tool("Unified diff", crate::icon!("rows-2", 16.), ui)
        } else {
            browser::tool("Side-by-side diff", crate::icon!("columns-2", 16.), ui)
        };
        toggle
            // The same button under both names, so that it keeps the keyboard.
            .id("diff-layout")
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|views, _, _, cx| views.toggle_split(cx)))
    }

    fn toggle_split(&mut self, cx: &mut Context<Self>) {
        let Some(Load::Ready(Page::Preview(page))) = self.page.as_ref() else {
            return;
        };
        let Some(patch) = &page.doc.patch else { return };
        // Anchor the new layout to the first visible original patch line.
        let current = {
            let scroll = page.scroll.0.borrow();
            let rows = if self.git_panel.split {
                patch.split.len()
            } else {
                page.doc.rows.len()
            };
            scroll.last_item_size.map_or(0, |sz| {
                let row = sz.contents.height / rows.max(1) as f32;
                (-scroll.base_handle.offset().y / row).round() as usize
            })
        };
        let target = if self.git_panel.split {
            patch.split.get(current).map_or(0, |row| row.first())
        } else {
            patch.split_index(current)
        };
        self.git_panel.split = !self.git_panel.split;
        page.scroll
            .scroll_to_item_strict(target, ScrollStrategy::Top);
        cx.notify();
    }

    pub(super) fn changed_files_button(
        &self,
        patch: &Patch,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        crate::button::reach(div().id("git-files"))
            .role(gpui::Role::Button)
            .aria_label(tr("File changes"))
            .aria_expanded(self.git_panel.files)
            .cursor_pointer()
            .text_color(rgb(ui.link))
            .hover(move |s| s.bg(rgb(ui.hover)))
            .px_1()
            .rounded_sm()
            .aria_keyshortcuts("F")
            .tooltip(tip("F"))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|views, _, _, cx| views.toggle_files(cx)))
            .child(if self.git_panel.files {
                tr("Back").to_owned()
            } else if patch.unlisted.is_some() {
                tr("File changes").to_owned()
            } else {
                format!("{} ({})", tr("File changes"), patch.files.len())
            })
    }

    fn toggle_files(&mut self, cx: &mut Context<Self>) {
        self.git_panel.files = !self.git_panel.files;
        cx.notify();
    }

    /// Go to a changed file in the patch.
    fn open_change(&mut self, index: usize, cx: &mut Context<Self>) {
        let split = self.git_panel.split;
        let Some(Load::Ready(Page::Preview(page))) = &mut self.page else {
            return;
        };
        let details = page.details_count();
        page.file.set(details + index);
        // A commit without a patch has only its message.
        let patch = page
            .doc
            .patch
            .as_ref()
            .filter(|_| !page.doc.rows.is_empty());
        if let Some(patch) = patch
            && let Some(change) = patch.files.get(index)
        {
            let row = if split {
                patch.split_index(change.row)
            } else {
                change.row
            };
            page.scroll.scroll_to_item_strict(row, ScrollStrategy::Top);
            page.line.set(details + change.row);
            self.git_panel.files = false;
        }
        cx.notify();
    }

    pub(super) fn changed_files(
        &self,
        pane: Div,
        patch: &Patch,
        page: &Preview,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        let mut content = div()
            .id("git-changes")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&page.list)
            .px_2()
            .py_1()
            .children(details(&patch.message, &page.file, ui))
            .children(patch.unlisted.map(crate::speech::text));
        let message = patch.message.len();
        for (index, change) in patch.files.iter().enumerate() {
            let selected = page.file.is(|&row| row == message + index);
            let item = div()
                .id(("git-file", index))
                .when(index == 0 && message > 0, |row| row.mt_2());
            let tone = match change.status {
                'A' => lane_color(2, ui),
                'D' => ui.error,
                'R' => lane_color(1, ui),
                _ => ui.link,
            };
            content = content.child(
                selectable(
                    item,
                    format!("{} {}", change.status, change.path),
                    selected,
                    ui,
                )
                .aria_position_in_set(index)
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .py_1()
                .px_1()
                .rounded_sm()
                .hover(move |s| s.bg(rgb(ui.hover)))
                .tooltip(tip(match &change.previous_path {
                    Some(old) => format!("{old}\n{}", change.path),
                    None => change.path.clone(),
                }))
                .child(div().text_color(rgb(tone)).child(change.status.to_string()))
                .when_some(change.previous_path.as_ref(), |row, old| {
                    row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(ui.muted))
                            .child(old.clone()),
                    )
                    .child(crate::icon!("arrow-right", 14.).text_color(rgb(ui.muted)))
                })
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .child(change.path.clone()),
                )
                .when_some(change.path_in_project.clone(), |row, path| {
                    row.child(
                        browser::tool(Related::LABEL, crate::icon!("bot", 16.), ui).on_click(
                            cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(Related(path.clone()));
                            }),
                        ),
                    )
                })
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(move |views, _, _, cx| views.open_change(index, cx))),
            );
        }
        let mut footer = status_bar(ui, cx);
        if !page.doc.rows.is_empty() {
            footer = footer.child(self.changed_files_button(patch, ui, cx));
        }
        if page.doc.truncated {
            footer = footer.child(
                div()
                    .text_color(rgb(ui.warning))
                    .child(crate::speech::text(tr("Partial preview  ·  "))),
            );
        }
        let files = patch.files.len();
        pane.child(crate::speech::list(tr("File changes"), files, content))
            .child(footer)
    }
}

/// The fields and the message of a commit. A click copies the value of a
/// field or a line of the message.
pub(super) fn details(
    message: &[Row],
    cursor: &Cursor<usize>,
    ui: UiColors,
) -> impl Iterator<Item = Stateful<Div>> {
    let fields = field_count(message);
    message.iter().enumerate().map(move |(index, row)| {
        let line = &*row.text;
        let label = field_label(row, index < fields);
        let value = copied_value(row, label);
        let text = StyledText::new(if line.is_empty() { " " } else { line }.to_owned());
        let item = div()
            .id(("git-detail", index))
            .w_full()
            .whitespace_normal()
            .child(match label {
                Some(label) => {
                    text.with_highlights([(0..label + 1, Hsla::from(rgb(ui.muted)).into())])
                }
                None => text,
            });
        let selected = cursor.is(|&row| row == index);
        selectable(item, line.to_owned(), selected, ui).when(!line.is_empty(), |row| {
            row.cursor_pointer()
                .rounded_sm()
                .hover(move |s| s.bg(rgb(ui.hover)))
                .tooltip(tip(tr("Copy")))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(value.clone()))
                })
        })
    })
}

/// The first empty line separates the fields from the message.
fn field_count(message: &[Row]) -> usize {
    message
        .iter()
        .position(|row| row.text.is_empty())
        .unwrap_or(message.len())
}

/// The length of the name before the value of a field.
fn field_label(row: &Row, field: bool) -> Option<usize> {
    field.then(|| row.text.find(": ")).flatten()
}

fn copied_value(row: &Row, label: Option<usize>) -> String {
    let mut value = row.copy_text();
    if let Some(label) = label {
        value.drain(..label + 2);
    }
    value
}

/// What a click on a line of the details copies.
fn detail_value(message: &[Row], index: usize) -> Option<String> {
    let row = message.get(index).filter(|row| !row.text.is_empty())?;
    let label = field_label(row, index < field_count(message));
    Some(copied_value(row, label))
}

fn reference(refs: &str) -> Option<(String, usize)> {
    let first = refs.split(", ").next().filter(|s| !s.is_empty())?;
    let (label, tone) = if let Some(branch) = first.strip_prefix("HEAD -> refs/heads/") {
        (format!("HEAD · {branch}"), 0)
    } else if let Some(branch) = first.strip_prefix("refs/heads/") {
        (branch.to_owned(), 2)
    } else if let Some(tag) = first.strip_prefix("tag: refs/tags/") {
        (format!("tag: {tag}"), 3)
    } else if let Some(branch) = first.strip_prefix("refs/remotes/") {
        (branch.to_owned(), 1)
    } else {
        (first.to_owned(), 0)
    };
    Some((label, tone))
}

fn lane_color(lane: usize, ui: UiColors) -> u32 {
    if Color(ui.field).is_light() {
        [
            0x1664b5, 0x8442b0, 0x107448, 0x995018, 0xbc365d, 0x076974, 0x6d56ab, 0x963c1e,
        ][lane]
    } else {
        [
            0x70b6ff, 0xd1a1ff, 0x58d9a1, 0xffbb70, 0xff8bab, 0x5cdbeb, 0xb2b0ff, 0xff9771,
        ][lane]
    }
}

// Drop to a simple node list for unusually tangled histories. Drawing only
// part of an eight-plus-lane merge would imply connections that don't exist.
fn graph(node: &Node, columns: usize, ui: UiColors) -> impl IntoElement {
    let (lane, incoming, parents, columns) = if columns > 8 {
        (0, 0, 0, 1)
    } else {
        (node.lane, node.incoming, node.parents, columns)
    };
    let step = if columns > 5 { 10. } else { 14. };
    let width = px(28. + step * (columns - 1) as f32);
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let mid = bounds.center().y;
            let x = |i: usize| bounds.left() + px(14. + step * i as f32);
            for col in 0..columns {
                let color = rgb(lane_color(col, ui));
                if incoming & (1 << col) != 0 {
                    let bottom = if col == lane { mid } else { bounds.bottom() };
                    w.paint_quad(fill(
                        Bounds::from_corners(
                            point(x(col) - px(1.), bounds.top()),
                            point(x(col) + px(1.), bottom),
                        ),
                        color,
                    ));
                }
                if parents & (1 << col) != 0 {
                    let mut path = PathBuilder::stroke(px(2.));
                    path.move_to(point(x(lane), mid));
                    let bend = mid + bounds.size.height / 4.;
                    path.cubic_bezier_to(
                        point(x(col), bounds.bottom()),
                        point(x(lane), bend),
                        point(x(col), bend),
                    );
                    if let Ok(path) = path.build() {
                        let edge = if incoming & (1 << col) == 0 {
                            col
                        } else {
                            lane
                        };
                        w.paint_path(path, rgb(lane_color(edge, ui)));
                    }
                }
            }
            let radius = if parents.count_ones() > 1 { 5. } else { 4. };
            let dot = |r: f32| {
                Bounds::new(
                    point(x(lane) - px(r), mid - px(r)),
                    size(px(2. * r), px(2. * r)),
                )
            };
            w.paint_quad(fill(dot(radius + 1.5), rgb(ui.field)).corner_radii(px(radius + 1.5)));
            w.paint_quad(fill(dot(radius), rgb(lane_color(lane, ui))).corner_radii(px(radius)));
            if parents.count_ones() > 1 {
                w.paint_quad(fill(dot(2.), rgb(ui.field)).corner_radii(px(2.)));
            }
        },
    )
    .w(width)
    .h_full()
    .flex_none()
}
