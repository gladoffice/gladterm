//! Local project views. Selection belongs to the window, not a PTY.
mod archive;
mod browser;
pub(crate) mod data;
mod edit;
mod git;
mod hex;
#[cfg_attr(feature = "distribution", path = "views/distribution_icons.rs")]
mod icons;
mod image;
mod inspection;
mod media;
mod menu;
mod navigation;
mod transfer;

use crate::{
    i18n::{msg, tr},
    platform::process,
    tabs::tip,
    theme::{Color, UiColors},
};
use data::{Document, Entry, Row, View};
use gpui::{
    AnyElement, ClipboardItem, Context, Div, EventEmitter, FocusHandle, Hsla,
    ListHorizontalSizingBehavior, MouseButton, Stateful, StyledText, Task, UniformListScrollHandle,
    div, prelude::*, px, rgb, uniform_list,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use unicode_width::UnicodeWidthStr;

fn chevron(expanded: bool, color: u32) -> gpui::Div {
    let icon = if expanded {
        crate::icon!("chevron-down", 14.)
    } else {
        crate::icon!("chevron-right", 14.)
    };
    icon.text_color(rgb(color))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) enum Kind {
    Files,
    Editor,
    Git,
}

// Dropping the owner of the foreground task also drops its continuation.
// An old directory listing or diff cannot replace a newer selection.
enum Load<T> {
    Pending { _task: Task<()> },
    Ready(T),
    Message(String),
}

enum Page {
    Editor(Box<edit::Edit>),
    Preview(Box<Preview>),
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
    menu: Option<menu::Menu<menu::ViewerAction>>,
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
    clipboard: Option<transfer::Clip>,
    changing: Option<transfer::Running>,
    pub(crate) follow: Follow,
    pub(crate) terminals: Vec<(u64, u64)>,
    menu: Option<browser::Menu>,
    pub(crate) notice: Option<String>,
    root: PathBuf,
    file: Option<PathBuf>,
    selection: Option<PathBuf>,
    editor_focus: FocusHandle,
    show_preview: bool,
    viewport: image::Viewport,
    dirs: HashMap<PathBuf, Load<Vec<Entry>>>,
    tree: Vec<(usize, Entry)>,
    tree_scroll: UniformListScrollHandle,
    visible: Vec<Kind>,
    pages: HashMap<Kind, Load<Page>>,
    file_scope: bool,
    git: git::Mode,
}

impl EventEmitter<Kind> for Views {}

impl Views {
    pub(crate) fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        Self {
            nav: navigation::Navigation::new(&root, cx),
            clipboard: None,
            changing: None,
            follow: Follow::Fixed,
            terminals: vec![],
            menu: None,
            notice: None,
            root,
            file: None,
            selection: None,
            editor_focus: cx.focus_handle(),
            show_preview: false,
            viewport: Default::default(),
            dirs: HashMap::new(),
            tree: vec![],
            tree_scroll: UniformListScrollHandle::default(),
            visible: vec![],
            pages: HashMap::new(),
            file_scope: false,
            git: git::Mode::History,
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
                self.load_page(
                    kind,
                    if kind == Kind::Git {
                        self.git.view()
                    } else {
                        View::Code
                    },
                    cx,
                );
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

    // Saving replaces the file. Keep its tree row and clipboard entry usable.
    fn update_saved_entry(
        &mut self,
        path: &Path,
        inode: u64,
        details: data::Details,
        cx: &mut Context<Self>,
    ) {
        if let Some(clip) = &mut self.clipboard
            && clip.entry.path == path
        {
            clip.entry.inode = inode;
            clip.entry.details = Some(details);
        }
        let Some(parent) = path.parent() else { return };
        match self.dirs.get_mut(parent) {
            Some(Load::Ready(entries)) => {
                if let Some(entry) = entries.iter_mut().find(|e| e.path == path) {
                    entry.inode = inode;
                    entry.details = Some(details);
                    self.rebuild_tree();
                }
            }
            // This listing may have read the folder before the replacement.
            Some(Load::Pending { .. }) => self.expand(parent.to_owned(), cx),
            _ => {}
        }
    }

    fn choose(&mut self, item: Entry, cx: &mut Context<Self>) {
        if item.is_dir {
            self.selection = Some(item.path.clone());
            if matches!(self.dirs.get(&item.path), None | Some(Load::Message(_))) {
                self.expand(item.path, cx);
            } else {
                self.dirs.retain(|dir, _| !dir.starts_with(&item.path));
                self.rebuild_tree();
            }
        } else {
            self.open_file(item.path, cx);
        }
        cx.notify();
    }

    pub(crate) fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn restore_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.selection = Some(path.clone());
        self.file = Some(path);
        self.restore_file_address(cx);
        self.pages.remove(&Kind::Editor);
        if self.file_scope {
            self.reset_git();
        }
        self.load_visible(cx);
    }

    fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.cancel_navigation();
        if let Some(active) = self.guard_edit(cx) {
            return cx.emit(active);
        }
        self.restore_file(path, cx);
        cx.emit(Kind::Editor);
    }

    fn load_page(&mut self, kind: Kind, view: View, cx: &mut Context<Self>) {
        if kind == Kind::Editor {
            if matches!(view, View::Pdf(_)) {
                self.viewport.scroll = Default::default();
                self.viewport.page_field = None;
            } else {
                self.viewport = Default::default();
            }
        }
        let backwards = matches!(view,View::TextPart(next,from) if next + 1 == from.index);
        let auto = !matches!(view, View::Encoded(_));
        let file = if kind == Kind::Editor || self.file_scope {
            let Some(path) = self.file.clone() else {
                return;
            };
            Some(path)
        } else {
            None
        };
        let root = self.root.clone();
        let cancel = process::CancelOnDrop::default();
        let canceled = cancel.flag();
        let job = cx.background_spawn(async move {
            process::cancelable(canceled, || {
                let doc = data::load_view(&root, file.as_deref(), view)?;
                let widest = widest_row(&doc.rows);
                Ok::<_, String>((doc, widest))
            })
        });
        let task = cx.spawn(async move |this, cx| {
            // Dropping a superseded load also stops its helper process.
            let _cancel = cancel;
            let result = job.await;
            let _ = this.update(cx, |views, cx| {
                let state = match result {
                    Ok((mut doc, widest)) => {
                        if kind == Kind::Editor {
                            views.show_preview = auto && matches!(doc.inspection, Some(ref i) if !matches!(i, inspection::Inspection::Description(_)));
                        }
                        if let Some(source) = doc.source.take() {
                            let edit = views.new_editor(source, doc.inspection, cx);
                            Load::Ready(Page::Editor(Box::new(edit)))
                        } else {
                            let scroll = UniformListScrollHandle::new();
                            if backwards {
                                scroll.scroll_to_bottom();
                            }
                            Load::Ready(Page::Preview(Box::new(Preview {
                                doc,
                                widest,
                                scroll,
                                copied: None,
                                menu: None,
                            })))
                        }
                    }
                    Err(error) => Load::Message(error),
                };
                views.pages.insert(kind, state);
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
        match kind {
            Kind::Files => self.browser_bar(ui, cx),
            Kind::Git => self.git_bar(ui, cx),
            Kind::Editor => self.editor_bar(ui, cx),
        }
    }

    fn tree_row(&self, index: usize, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let (depth, entry) = &self.tree[index];
        let selected = self.selection.as_ref() == Some(&entry.path);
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
            .map(|r| crate::tabs::draggable(r, entry.clone(), filename(&entry.path)))
            .when(entry.is_dir, |r| {
                Self::drop_folder(r, entry.path.clone(), ui, cx)
            })
            .when(
                self.clipboard
                    .as_ref()
                    .is_some_and(|clip| clip.is_cut(entry)),
                |r| r.opacity(0.55),
            )
            .when(label.width() + depth * 2 > 18, |row| {
                row.tooltip(tip(display_path(relative)))
            })
            .h(px(21.))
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
            .child(
                div()
                    .w(px(16.))
                    .flex_none()
                    .when(entry.is_dir, |d| d.child(chevron(expanded, ui.muted))),
            )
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
        pane = pane.children(self.transfer_status(ui, cx));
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
        pane = pane.children(crate::scrollbar::vertical(&self.tree_scroll, cx));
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
        if let Some(path) = &self.selection
            && let Some(parent) = path.parent()
            && let Some(Load::Ready(entries)) = self.dirs.get(parent)
            && let Some(info) = entries
                .iter()
                .find(|e| e.path == *path)
                .and_then(|e| e.details)
        {
            let mode = info.permissions();
            let mut label = format!("{}   {mode}", filename(path));
            if let Some(bytes) = info.bytes {
                label.push_str(&format!("   {bytes} B"));
            }
            pane = pane.child(
                status_bar(ui, 26., cx)
                    .id("file-details")
                    .justify_between()
                    .tooltip(tip(label))
                    .child(div().truncate().child(mode))
                    .children(info.size().map(|size| div().flex_none().child(size))),
            );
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
        if let Some(commit) = &row.commit {
            return self.commit_row(item, row, commit, ui, cx);
        }
        let prefs = cx.global::<crate::theme::Preferences>();
        let colors = prefs.code();
        let code = kind == Kind::Editor && !page.doc.binary;
        let light = if code {
            colors.background.is_light()
        } else {
            Color(ui.field).is_light()
        };
        let size = if kind == Kind::Editor {
            f32::from(prefs.editor_size)
        } else {
            12.
        };
        let mut item = item
            .h(px((size + 6.).max(21.)))
            .items_center()
            .px_2()
            .text_size(px(size))
            .line_height(px(size + 6.))
            .whitespace_nowrap();
        if kind == Kind::Editor && !page.doc.binary {
            let number = page.line_number(index);
            let continuation = index > 0 && page.line_number(index - 1) == number;
            let digits = page.line_number(page.doc.rows.len() - 1).ilog10() + 1;
            item = item
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                        v.open_viewer_menu(index, e, w, cx)
                    }),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(43_f32.max((digits as f32 + 1.) * size * 0.6)))
                        .pr_2()
                        .text_right()
                        .text_color(rgb(colors.line_number.0))
                        .when(!continuation, |d| d.child(number.to_string())),
                );
        } else if kind == Kind::Git {
            if row.text.starts_with('+') && !row.text.starts_with("+++") {
                item = item.bg(rgb(if light { 0xe0f6ea } else { 0x142d2c }));
            } else if row.text.starts_with('-') && !row.text.starts_with("---") {
                item = item.bg(rgb(if light { 0xffe6eb } else { 0x35222c }));
            }
        }
        item.when(code, |s| s.text_color(rgb(colors.foreground.0)))
            .hover(move |s| {
                s.bg(rgb(if code {
                    colors.current_line.0
                } else {
                    ui.hover
                }))
            })
            .when(page.copied == Some(index), |s| {
                s.bg(rgb(if code {
                    colors.selection.0
                } else {
                    ui.selected
                }))
            })
            .child(div().flex_none().child(styled(row, light, colors.syntax)))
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
        let state = self.pages.get(&kind);
        if kind == Kind::Editor
            && self.show_preview
            && let Some(Load::Ready(page)) = state
            && let Some(preview) = page.inspection()
        {
            return pane.track_focus(&self.editor_focus).child(preview.render(
                &self.viewport,
                ui,
                cx,
            ));
        }
        let page = match state {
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
            Some(Load::Message(message)) => {
                return pane
                    .when_some(self.editor_focus(kind), |p, focus| p.track_focus(&focus))
                    .child(note(ui, message));
            }
            Some(Load::Ready(Page::Editor(edit))) => return edit.body(pane, ui, cx),
            Some(Load::Ready(Page::Preview(page))) => page,
        };
        let pane = pane.when_some(self.editor_focus(kind), |p, focus| p.track_focus(&focus));
        let pane = pane.when_some(page.menu.as_ref(), |p, m| {
            p.child(m.render(cx, Self::viewer_command))
        });
        let doc = &page.doc;
        let history = kind == Kind::Git && self.git == git::Mode::History;
        if doc.rows.is_empty() {
            return pane.child(note(
                ui,
                match kind {
                    Kind::Git if history => tr("No commits for this selection."),
                    Kind::Git => tr("No tracked changes for this selection."),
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
        .when(!history, |s| {
            s.font(crate::fonts::Face::Editor.current(cx))
                .with_width_from_item(page.widest)
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        });
        let footer = status_bar(ui, 30., cx).text_color(rgb(if doc.truncated {
            ui.warning
        } else {
            ui.muted
        }));
        if let Some(from) = page.doc.text_part {
            let (part, count) = (from.index, from.count);
            let scroll = page.scroll.0.borrow().base_handle.clone();
            let list =
                list.on_scroll(cx.listener(move |views, event: &gpui::ScrollEvent, w, cx| {
                    let delta = event.delta.pixel_delta(w.line_height());
                    if event.modifiers.shift || delta.y.abs() <= delta.x.abs() {
                        return;
                    }
                    let y = scroll.offset().y;
                    let next =
                        if delta.y < px(0.) && y <= -scroll.max_offset().y && part + 1 < count {
                            part + 1
                        } else if delta.y > px(0.) && y >= px(0.) && part > 0 {
                            part - 1
                        } else {
                            return;
                        };
                    views.load_page(Kind::Editor, View::TextPart(next, from), cx);
                    cx.stop_propagation();
                    cx.notify();
                }));

            let button = |label, icon, target| {
                browser::tool(label, icon, ui)
                    .when(target == part, |b| b.opacity(0.35).cursor_default())
                    .when(target != part, |b| {
                        b.on_click(cx.listener(move |views, _, _, cx| {
                            views.load_page(Kind::Editor, View::TextPart(target, from), cx)
                        }))
                    })
            };
            let position = msg("Page {} of {}", &[&(part + 1), &count]);
            return pane
                .child(list)
                .children(crate::scrollbar::vertical(&page.scroll, cx))
                .child(
                    footer
                        .child(button("First page", crate::icon!("chevrons-left", 16.), 0))
                        .child(button(
                            "Previous page",
                            crate::icon!("chevron-left", 16.),
                            part.saturating_sub(1),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .text_center()
                                .truncate()
                                .child(format!("{position}  ·  {}", tr("Read only"))),
                        )
                        .child(button(
                            "Next page",
                            crate::icon!("chevron-right", 16.),
                            (part + 1).min(count - 1),
                        ))
                        .child(button(
                            "Last page",
                            crate::icon!("chevrons-right", 16.),
                            count - 1,
                        )),
                );
        }
        let mut status = if let Some(i) = page.copied {
            msg("Copied line {}", &[&(i + 1)])
        } else if history {
            tr("Select a commit for its diff").into()
        } else {
            tr("Click a line to copy").into()
        };
        if doc.truncated {
            status.insert_str(0, tr("Partial preview  ·  "));
        }
        pane.child(list)
            .children(crate::scrollbar::vertical(&page.scroll, cx))
            .child(footer.child(div().truncate().child(status)))
    }

    pub(crate) fn render_view(&self, kind: Kind, cx: &mut Context<Self>) -> AnyElement {
        let prefs = cx.global::<crate::theme::Preferences>();
        let ui = prefs.colors().ui();
        let background = if kind == Kind::Editor
            && (self.editing_text()
                || matches!(self.pages.get(&kind),Some(Load::Ready(Page::Preview(page))) if !page.doc.binary))
        {
            prefs.code().background.0
        } else {
            ui.field
        };
        div()
            .id(("view", kind as usize))
            .bg(prefs.pane_background(background))
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .font(crate::fonts::Face::Interface.current(cx))
            .text_size(crate::theme::ui_text(cx, 13.))
            .line_height(px(18.))
            .text_color(rgb(ui.text))
            .when(kind == Kind::Editor, |s| {
                s.capture_key_down(cx.listener(Self::file_address_key))
            })
            .child(self.toolbar(kind, ui, cx))
            .when(kind == Kind::Editor, |s| {
                s.when_some(self.nav.file_error.as_ref(), |s, error| {
                    s.child(
                        div()
                            .px_2()
                            .py_1()
                            .text_color(rgb(ui.error))
                            .child(error.clone()),
                    )
                })
            })
            .child(if kind == Kind::Files {
                self.files(ui, cx)
            } else {
                self.document(kind, ui, cx)
            })
            .when(kind == Kind::Editor, |pane| {
                if let Some(Load::Ready(page)) = self.pages.get(&kind)
                    && let Some(inspection::Inspection::Description(message)) = page.inspection()
                {
                    pane.child(note(ui, message))
                } else {
                    pane
                }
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

fn status_bar(ui: UiColors, height: f32, cx: &gpui::App) -> Div {
    cx.global::<crate::theme::Preferences>()
        .status_bar(strip(ui, cx))
        .h(px(height))
        .border_t_1()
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

fn styled(row: &Row, light: bool, palette: crate::theme::syntax::Palette) -> StyledText {
    StyledText::new(row.text.clone()).with_highlights(
        row.spans
            .iter()
            .map(|(range, ink)| (range.clone(), palette.paint(*ink, light).into())),
    )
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
