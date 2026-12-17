//! Local project views. Selection belongs to the window, not a PTY.
mod browser;
pub(crate) mod data;
mod edit;
mod hex;
mod icons;
mod navigation;

use crate::{
    i18n::{msg, tr},
    tabs::tip,
    theme::{Color, Theme, UiColors},
};
use data::{Document, Entry, Row, View};
use gpui::{
    AnyElement, ClipboardItem, Context, Div, EventEmitter, FocusHandle, FontWeight, Hsla,
    ListHorizontalSizingBehavior, MouseButton, Stateful, StyledText, Task, UniformListScrollHandle,
    div, prelude::*, px, rgb, uniform_list,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Kind {
    Files,
    Text,
    Hex,
    History,
    Diff,
}

// Dropping the owner of the foreground task also drops its continuation.
// An old directory listing or diff cannot replace a newer selection.
enum Load<T> {
    Pending { _task: Task<()> },
    Ready(T),
    Message(String),
}

enum Page {
    Editor(edit::Edit),
    Preview(Preview),
}

impl Load<Page> {
    fn protected(&self, cx: &gpui::App) -> bool {
        matches!(self, Self::Ready(Page::Editor(editor)) if editor.protected(cx))
    }
}

struct Preview {
    doc: Document,
    widest: Option<usize>,
    scroll: UniformListScrollHandle,
    copied: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Follow {
    #[default]
    Fixed,
    Active,
    Session(u64),
}

pub(crate) struct Cd(pub PathBuf);
pub(crate) struct ReturnFocus;
impl EventEmitter<Cd> for Views {}
impl EventEmitter<ReturnFocus> for Views {}

pub(crate) struct Views {
    nav: navigation::Navigation,
    pub(crate) follow: Follow,
    pub(crate) terminals: Vec<(u64, u64)>,
    menu: Option<browser::Menu>,
    pub(crate) notice: Option<String>,
    root: PathBuf,
    file: Option<PathBuf>,
    code_focus: FocusHandle,
    hex_focus: FocusHandle,
    dirs: HashMap<PathBuf, Load<Vec<Entry>>>,
    tree: Vec<(usize, Entry)>,
    tree_scroll: UniformListScrollHandle,
    visible: Vec<Kind>,
    pages: HashMap<Kind, Load<Page>>,
    file_scope: bool,
    revision: Option<String>,
}

impl EventEmitter<Kind> for Views {}

impl Views {
    pub(crate) fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            nav: navigation::Navigation::new(&root, cx),
            follow: Follow::Fixed,
            terminals: vec![],
            menu: None,
            notice: None,
            root,
            file: None,
            code_focus: cx.focus_handle(),
            hex_focus: cx.focus_handle(),
            dirs: HashMap::new(),
            tree: vec![],
            tree_scroll: UniformListScrollHandle::default(),
            visible: vec![],
            pages: HashMap::new(),
            file_scope: false,
            revision: None,
        }
    }

    pub(crate) fn set_visible(&mut self, visible: &[Kind], cx: &mut Context<Self>) {
        if !visible.contains(&Kind::Files) {
            self.menu = None;
        }
        self.visible = visible.to_vec();
        self.pages
            .retain(|kind, page| visible.contains(kind) || page.protected(cx));
        self.load_visible(cx);
    }

    fn load_visible(&mut self, cx: &mut Context<Self>) {
        for kind in self.visible.clone() {
            if kind == Kind::Files {
                if self.dirs.is_empty() {
                    self.expand(self.root.clone(), cx);
                }
            } else if !self.pages.contains_key(&kind) {
                self.load_page(kind, false, cx);
            }
        }
        cx.notify();
    }

    fn expand(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let target = path.clone();
        let job = cx.background_spawn(async move { data::load_dir(&target) });
        let dir = path.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |views, cx| {
                let state = match result {
                    Ok(entries) => Load::Ready(entries),
                    Err(error) => Load::Message(error),
                };
                views.dirs.insert(dir, state);
                views.rebuild_tree();
                cx.notify();
            });
        });
        self.dirs.insert(path, Load::Pending { _task: task });
    }

    // Rebuild only on expansion/collapse. Scrolling only shapes visible names.
    fn rebuild_tree(&mut self) {
        fn append(
            dirs: &HashMap<PathBuf, Load<Vec<Entry>>>,
            path: &Path,
            depth: usize,
            rows: &mut Vec<(usize, Entry)>,
        ) {
            if let Some(Load::Ready(entries)) = dirs.get(path) {
                for entry in entries {
                    rows.push((depth, entry.clone()));
                    if entry.is_dir {
                        append(dirs, &entry.path, depth + 1, rows);
                    }
                }
            }
        }
        self.tree.clear();
        append(&self.dirs, &self.root, 0, &mut self.tree);
    }

    fn choose(&mut self, item: Entry, cx: &mut Context<Self>) {
        if item.is_dir {
            if matches!(self.dirs.get(&item.path), None | Some(Load::Message(_))) {
                self.expand(item.path, cx);
            } else {
                self.dirs.retain(|dir, _| !dir.starts_with(&item.path));
                self.rebuild_tree();
            }
        } else {
            self.open_file(item.path, Kind::Text, true, cx);
        }
        cx.notify();
    }

    fn open_file(
        &mut self,
        path: PathBuf,
        kind: Kind,
        detect_binary: bool,
        cx: &mut Context<Self>,
    ) {
        self.cancel_navigation();
        if let Some(active) = self.guard_edit(cx) {
            return cx.emit(active);
        }
        self.file = Some(path);
        self.pages.remove(&Kind::Hex);
        self.pages.remove(&Kind::Text);
        if self.file_scope {
            self.reset_git();
        }
        self.load_page(kind, detect_binary, cx);
        cx.emit(kind);
    }

    fn reset_git(&mut self) {
        self.revision = None;
        self.pages.remove(&Kind::History);
        self.pages.remove(&Kind::Diff);
    }

    fn load_page(&mut self, kind: Kind, detect_binary: bool, cx: &mut Context<Self>) {
        let view = match kind {
            Kind::Files => unreachable!(),
            Kind::Text => View::Code,
            Kind::Hex => View::Hex,
            Kind::History => View::History,
            Kind::Diff => View::Diff(self.revision.clone()),
        };
        let file = if matches!(kind, Kind::Text | Kind::Hex) {
            let Some(path) = self.file.clone() else {
                return;
            };
            Some(path)
        } else if self.file_scope {
            self.file.clone()
        } else {
            None
        };
        let root = self.root.clone();
        let job = cx.background_spawn(async move {
            let doc = data::load_view(&root, file.as_deref(), view)?;
            let widest = widest_row(&doc.rows);
            Ok::<_, String>((doc, widest))
        });
        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |views, cx| {
                let mut target = kind;
                let state = match result {
                    Ok((mut doc, widest)) => {
                        if kind == Kind::Text && doc.binary {
                            // The loader already formatted these bytes as hex.
                            views.pages.insert(
                                kind,
                                Load::Message(
                                    tr("Binary file. Open Hex to inspect the bytes.").into(),
                                ),
                            );
                            // Only a file pick requests automatic navigation. A
                            // refresh or explicit Text click must stay put.
                            if !detect_binary {
                                cx.notify();
                                return;
                            }
                            target = Kind::Hex;
                            cx.emit(target);
                        }
                        if let Some(source) = doc.source.take() {
                            Load::Ready(Page::Editor(views.new_editor(target, source, cx)))
                        } else {
                            Load::Ready(Page::Preview(Preview {
                                doc,
                                widest,
                                scroll: Default::default(),
                                copied: None,
                            }))
                        }
                    }
                    Err(error) => Load::Message(error),
                };
                views.pages.insert(target, state);
                cx.notify();
            });
        });
        self.pages.insert(kind, Load::Pending { _task: task });
    }

    fn refresh(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if kind == Kind::Files {
            self.dirs.clear();
            self.tree.clear();
            self.tree_scroll = Default::default();
        }
        self.pages.remove(&kind);
        self.load_visible(cx);
    }

    fn collapse_folders(&mut self, cx: &mut Context<Self>) {
        self.dirs.retain(|dir, _| dir == &self.root);
        self.rebuild_tree();
        self.tree_scroll = Default::default();
        cx.notify();
    }

    fn toolbar(&self, kind: Kind, ui: UiColors, cx: &Context<Self>) -> Div {
        if kind == Kind::Files {
            return self.browser_bar(ui, cx);
        }
        let mut bar = strip(ui, cx).h(px(36.)).border_b_1();
        if matches!(kind, Kind::History | Kind::Diff) {
            for (label, file) in [("Project", false), ("File", true)] {
                if !file || self.file.is_some() {
                    bar = bar.child(button(ui, label, self.file_scope == file).on_click(
                        cx.listener(move |views, _, _, cx| {
                            if views.file_scope != file {
                                views.file_scope = file;
                                views.reset_git();
                                views.load_visible(cx);
                            }
                        }),
                    ));
                }
            }
            if kind == Kind::Diff {
                bar = bar.child(button(ui, "Worktree", self.revision.is_none()).on_click(
                    cx.listener(|views, _, _, cx| {
                        views.revision = None;
                        views.refresh(Kind::Diff, cx);
                    }),
                ));
            }
            bar = bar.child(div().flex_1());
        } else {
            let path = self.file.as_ref();
            bar = bar.child(
                div()
                    .id("preview-title")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when_some(path, |d, p| d.tooltip(tip(display_path(p))))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        path.map(|p| filename(p))
                            .unwrap_or_else(|| tr("No file").into()),
                    ),
            );
            if self.file.is_some() {
                if let Some(Load::Ready(Page::Editor(edit))) = self.pages.get(&kind)
                    && edit.protected(cx)
                {
                    return edit.toolbar(kind, bar, ui, cx);
                }
                let (label, target) = if kind == Kind::Text {
                    ("Hex", Kind::Hex)
                } else {
                    ("Code", Kind::Text)
                };
                bar = bar.child(
                    button(ui, label, false)
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(target))),
                );
            }
        }
        bar.child(
            button(ui, "Refresh", false)
                .on_click(cx.listener(move |views, _, _, cx| views.refresh(kind, cx))),
        )
    }

    fn tree_row(&self, index: usize, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let (depth, entry) = &self.tree[index];
        let selected = self.file.as_ref() == Some(&entry.path);
        let expanded = self.dirs.contains_key(&entry.path);
        let mut label = filename(&entry.path);
        if let Some(Load::Ready(entries)) = self.dirs.get(&entry.path)
            && entries.is_empty()
        {
            label.push_str(tr("  (empty)"));
        }
        let relative = entry.path.strip_prefix(&self.root).unwrap_or(&entry.path);
        let item = entry.clone();
        div()
            .id(("entry", index))
            .when(label.width() + depth * 2 > 18, |row| {
                row.tooltip(tip(display_path(relative)))
            })
            .h(px(27.))
            .w_full()
            .flex()
            .items_center()
            .pl(px(10. + *depth as f32 * 14.))
            .pr_2()
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(ui.hover)))
            .when(selected, |s| {
                s.bg(rgb(ui.selected)).text_color(rgb(ui.link)).child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .w(px(2.))
                        .h_full()
                        .bg(rgb(ui.accent)),
                )
            })
            .child(div().w(px(16.)).flex_none().when(entry.is_dir, |d| {
                d.child(icons::chevron(expanded, ui.muted))
            }))
            .child(div().mr(px(6.)).flex_none().child(icons::entry(
                &entry.path,
                entry.is_dir,
                expanded,
                Color(ui.panel).is_light(),
            )))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let item = item.clone();
                    move |v, e: &gpui::MouseDownEvent, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        v.entry_menu(item.clone(), e.position, cx);
                    }
                }),
            )
            .child(div().min_w_0().truncate().child(label))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |views, _, _, cx| views.choose(item.clone(), cx)))
    }

    fn files(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let mut pane = div().flex_1().min_h_0().flex().flex_col();
        if let Some(text) = &self.notice {
            pane = pane.child(note(ui, text));
        }
        if self.tree.is_empty() {
            let text = match self.dirs.get(&self.root) {
                Some(Load::Message(e)) => e.as_str(),
                Some(Load::Ready(_)) => tr("This folder is empty."),
                _ => tr("Opening folder…"),
            };
            return pane.child(note(ui, text));
        }
        pane = pane.child(
            uniform_list(
                "tree",
                self.tree.len(),
                cx.processor(move |views, range: std::ops::Range<usize>, _, cx| {
                    range.map(|index| views.tree_row(index, ui, cx)).collect()
                }),
            )
            .track_scroll(&self.tree_scroll)
            .flex_1()
            .min_h_0(),
        );
        if let Some(error) = self.dirs.values().find_map(|dir| match dir {
            Load::Message(message) => Some(message.as_str()),
            _ => None,
        }) {
            pane = pane.child(note(ui, error));
        } else if self
            .dirs
            .values()
            .any(|dir| matches!(dir, Load::Ready(items) if items.len() == data::MAX_ENTRIES))
        {
            pane = pane.child(note(
                ui,
                &msg("Showing up to {} items per folder.", &[&data::MAX_ENTRIES]),
            ));
        }
        if self.file.is_some() {
            let mut actions = strip(ui, cx).h(px(34.)).border_t_1();
            for (label, kind) in [
                ("Code", Kind::Text),
                ("Hex", Kind::Hex),
                ("History", Kind::History),
                ("Diff", Kind::Diff),
            ] {
                actions = actions.child(button(ui, label, false).on_click(cx.listener(
                    move |views, _, _, cx| {
                        if matches!(kind, Kind::History | Kind::Diff) {
                            views.file_scope = true;
                            views.reset_git();
                            views.load_visible(cx);
                        }
                        cx.emit(kind);
                    },
                )));
            }
            pane = pane.child(actions);
        }
        pane
    }

    fn page_row(
        &self,
        kind: Kind,
        index: usize,
        page: &Preview,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let row = &page.doc.rows[index];
        let item = div()
            .id(("line", index))
            .flex()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        if let Some(commit) = row.commit.clone() {
            let metadata = StyledText::new(row.metadata.clone()).with_highlights([
                (0..8, Hsla::from(rgb(ui.link)).into()),
                (10..20, Hsla::from(rgb(ui.muted)).into()),
            ]);
            return item
                .tooltip(tip(row.text.clone()))
                .h(px(52.))
                .w_full()
                .flex_col()
                .justify_center()
                .px_3()
                .border_b_1()
                .border_color(rgb(ui.border))
                .hover(move |s| s.bg(rgb(ui.hover)))
                .when(self.revision.as_ref() == Some(&commit), |s| {
                    s.bg(rgb(ui.selected))
                })
                .child(div().truncate().text_size(px(13.)).child(row.text.clone()))
                .child(
                    div()
                        .truncate()
                        .font_family(crate::MONO)
                        .text_size(px(11.))
                        .text_color(rgb(ui.muted))
                        .child(metadata),
                )
                .on_click(cx.listener(move |views, _, _, cx| {
                    views.revision = Some(commit.clone());
                    views.refresh(Kind::Diff, cx);
                    cx.emit(Kind::Diff);
                }));
        }
        let light = Color(ui.field).is_light();
        let mut item = item
            .h(px(21.))
            .items_center()
            .px_2()
            .font_family(crate::MONO)
            .text_size(px(12.))
            .whitespace_nowrap();
        if kind == Kind::Text {
            item = item.child(
                div()
                    .flex_none()
                    .w(px(43.))
                    .pr_2()
                    .text_right()
                    .text_color(rgb(ui.muted))
                    .child((index + 1).to_string()),
            );
        } else if kind == Kind::Diff {
            if row.text.starts_with('+') && !row.text.starts_with("+++") {
                item = item.bg(rgb(if light { 0xe0f6ea } else { 0x142d2c }));
            } else if row.text.starts_with('-') && !row.text.starts_with("---") {
                item = item.bg(rgb(if light { 0xffe6eb } else { 0x35222c }));
            }
        }
        item.hover(move |s| s.bg(rgb(ui.hover)))
            .when(page.copied == Some(index), |s| s.bg(rgb(ui.selected)))
            .child(div().flex_none().child(styled(row, light)))
            .on_click(cx.listener(move |views, _, _, cx| {
                if let Some(Load::Ready(Page::Preview(page))) = views.pages.get_mut(&kind)
                    && let Some(row) = page.doc.rows.get(index)
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(row.copy_text()));
                    page.copied = Some(index);
                    cx.notify();
                }
            }))
    }

    fn document(&self, kind: Kind, ui: UiColors, cx: &Context<Self>) -> Div {
        let pane = div().flex_1().min_h_0().flex().flex_col();
        let page = match self.pages.get(&kind) {
            None => {
                return pane
                    .child(note(ui, tr("Choose a file to preview it.")))
                    .child(
                        div().px_3().flex().child(
                            button(ui, "Open Files", false)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Kind::Files))),
                        ),
                    );
            }
            Some(Load::Pending { .. }) => {
                return pane
                    .when_some(self.editor_focus(kind), |p, focus| p.track_focus(&focus))
                    .child(note(ui, tr("Loading…")));
            }
            Some(Load::Message(message)) => return pane.child(note(ui, message)),
            Some(Load::Ready(Page::Editor(edit))) => return edit.body(kind, pane, ui, cx),
            Some(Load::Ready(Page::Preview(page))) => page,
        };
        let doc = &page.doc;
        if doc.rows.is_empty() {
            return pane.child(note(
                ui,
                match kind {
                    Kind::History => tr("No commits for this selection."),
                    Kind::Diff => tr("No tracked changes for this selection."),
                    _ => tr("This file is empty."),
                },
            ));
        }
        let list = uniform_list(
            "content",
            doc.rows.len(),
            cx.processor(move |views, range: std::ops::Range<usize>, _, cx| {
                let Some(Load::Ready(Page::Preview(page))) = views.pages.get(&kind) else {
                    return Vec::new();
                };
                range
                    .map(|i| views.page_row(kind, i, page, ui, cx))
                    .collect()
            }),
        )
        .track_scroll(&page.scroll)
        .flex_1()
        .min_h_0()
        .when(kind != Kind::History, |s| {
            s.with_width_from_item(page.widest)
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        });
        let mut status = if let Some(i) = page.copied {
            msg("Copied line {}", &[&(i + 1)])
        } else if kind == Kind::History {
            tr("Select a commit for its diff").into()
        } else {
            tr("Click a line to copy").into()
        };
        if doc.truncated {
            status.insert_str(0, tr("Partial preview  ·  "));
        }
        let mut footer = strip(ui, cx)
            .h(px(30.))
            .border_t_1()
            .text_size(px(11.))
            .text_color(rgb(if doc.truncated { ui.warning } else { ui.muted }));
        if kind == Kind::Diff
            && let Some(id) = &self.revision
        {
            footer = footer.child(
                div()
                    .flex_none()
                    .text_color(rgb(ui.link))
                    .child(id[..8].to_owned()),
            );
        }
        if self.file_scope
            && matches!(kind, Kind::History | Kind::Diff)
            && let Some(file) = &self.file
        {
            footer = footer.child(div().min_w_0().truncate().child(filename(file)));
        }
        pane.child(list)
            .child(footer.child(div().truncate().child(status)))
    }

    pub(crate) fn render_view(&self, kind: Kind, cx: &mut Context<Self>) -> AnyElement {
        let ui = Theme::get(cx).ui();
        div()
            .id(("view", kind as usize))
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(ui.field))
            .font_family(cx.global::<crate::theme::Preferences>().ui_family.clone())
            .text_size(crate::theme::ui_text(cx, 13.))
            .line_height(px(18.))
            .text_color(rgb(ui.text))
            .child(self.toolbar(kind, ui, cx))
            .child(if kind == Kind::Files {
                self.files(ui, cx)
            } else {
                self.document(kind, ui, cx)
            })
            .into_any_element()
    }
}

fn widest_row(rows: &[Row]) -> Option<usize> {
    rows.iter()
        .enumerate()
        .max_by_key(|(_, row)| row.text.width())
        .map(|(i, _)| i)
}

fn filename(path: &Path) -> String {
    display_path(Path::new(path.file_name().unwrap_or(path.as_os_str())))
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().replace(char::is_control, "�")
}

fn strip(ui: UiColors, cx: &gpui::App) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .px_2()
        .gap_1()
        .overflow_hidden()
        .text_size(crate::theme::ui_text(cx, 12.))
        .bg(rgb(ui.panel))
        .border_color(rgb(ui.border))
}

fn button(ui: UiColors, label: &'static str, active: bool) -> Stateful<Div> {
    div()
        .id(label)
        .px(px(7.))
        .h(px(23.))
        .min_w_0()
        .flex()
        .items_center()
        .cursor_pointer()
        .tooltip(tip(tr(label)))
        .rounded_md()
        .bg(rgb(ui.control))
        .text_color(rgb(ui.text))
        .hover(move |s| s.bg(rgb(ui.hover)))
        .when(active, |s| s.bg(rgb(ui.selected)).text_color(rgb(ui.link)))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .child(div().min_w_0().truncate().child(tr(label)))
}

fn note(ui: UiColors, message: &str) -> Div {
    div()
        .p_3()
        .text_color(rgb(ui.muted))
        .whitespace_normal()
        .child(message.to_owned())
}

fn styled(row: &Row, light: bool) -> StyledText {
    StyledText::new(row.text.clone()).with_highlights(row.spans.iter().map(|(range, color)| {
        let mut ink = Hsla::from(rgb(*color));
        if light {
            // Retain syntax, hex and diff hues when the preview background changes.
            ink.l = 0.25;
        }
        (range.clone(), ink.into())
    }))
}

#[test]
fn preview_scroll_uses_the_widest_display_row_in_a_multilingual_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    let lines = ["e\u{301}".repeat(80), "x".repeat(100), "中".repeat(70)];
    std::fs::write(&path, lines.join("\n") + &"\n".repeat(256 * 1024)).unwrap();
    let doc = data::load_view(dir.path(), Some(&path), View::Code).unwrap();
    assert_eq!(widest_row(&doc.rows[..2]), Some(1));
    assert_eq!(widest_row(&doc.rows), Some(2));
}
