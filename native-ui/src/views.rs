//! Local project views. Selection belongs to the window, not a PTY.
mod archive;
mod browser;
mod capture;
pub(crate) mod data;
mod directory;
mod dropdown;
mod edit;
// Remove this once the views of the Files pane show facts and thumbnails.
#[allow(dead_code)]
mod facts;
mod git;
mod hex;
pub(crate) mod icons;
mod image;
pub(crate) use image::{fits, swap_channels};
mod inspection;
pub(crate) mod instances;
#[allow(dead_code)]
mod loader;
mod markdown;
pub(crate) use instances::{editor_views, files_views, git_views};
mod media;
mod multi;
mod navigation;
mod outline;
#[allow(dead_code)]
mod thumbnails;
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
    sync::Arc,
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
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Follow {
    #[default]
    Fixed,
    Auto,
    Files(u64),
    Active,
    Session {
        instance: gpui::SharedString,
        id: u64,
    },
    Closed,
}

impl Follow {
    pub(crate) fn session(view: &crate::wire::View) -> Self {
        Self::Session {
            instance: view.instance.clone().into(),
            id: view.id,
        }
    }
}

#[derive(Clone)]
pub(crate) struct OpenFile {
    pub root: PathBuf,
    pub path: PathBuf,
    pub pinned: bool,
    pub location: Option<(usize, usize)>,
}
impl EventEmitter<OpenFile> for Views {}

pub(crate) struct Cd(pub PathBuf);
pub(crate) struct Related(pub PathBuf);
impl Related {
    const LABEL: &'static str = "Related conversations";
    const SHORTCUT: &'static str = "Alt+H";
}
impl EventEmitter<Related> for Views {}

/// Select this file in a Files pane of the same window.
pub(crate) struct ShowInFiles(pub PathBuf);
impl EventEmitter<ShowInFiles> for Views {}

pub(crate) struct CloseDocument;
impl EventEmitter<CloseDocument> for Views {}

pub(crate) struct ReturnFocus;
impl EventEmitter<Cd> for Views {}
impl EventEmitter<ReturnFocus> for Views {}

pub(crate) struct Views {
    nav: navigation::Navigation,
    pub(crate) editor_target: Option<u64>,
    changing: Option<transfer::Running>,
    pub(crate) follow: Follow,
    pub(crate) local_service: Option<String>,
    menu: Option<browser::Menu>,
    dropdown: dropdown::Dropdown,
    outline: Option<Task<()>>,
    pub(crate) notice: Option<String>,
    root: PathBuf,
    file: Option<PathBuf>,
    selection: Option<PathBuf>,
    revealing: bool,
    multi: multi::Selection,
    documents: edit::Documents,
    editor_focus: FocusHandle,
    show_preview: bool,
    markdown: Option<gpui::Entity<markdown::Preview>>,
    viewport: image::Viewport,
    dirs: HashMap<PathBuf, directory::Listing>,
    monitor: Option<directory::Monitor>,
    file_status: directory::Status,
    selected_info: Option<directory::Selected>,
    tree: Vec<(usize, Arc<Entry>)>,
    tree_scroll: UniformListScrollHandle,
    kind: Kind,
    visible: bool,
    page: Option<Load<Page>>,
    file_scope: bool,
    git: git::Mode,
    git_panel: git::Panel,
}

impl EventEmitter<Kind> for Views {}

impl Views {
    pub(crate) fn new(
        kind: Kind,
        root: PathBuf,
        local_service: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            nav: navigation::Navigation::new(&root, cx),
            editor_target: None,
            changing: None,
            follow: if kind == Kind::Git {
                Follow::Auto
            } else {
                Follow::Fixed
            },
            local_service,
            menu: None,
            dropdown: Default::default(),
            outline: None,
            notice: None,
            root,
            file: None,
            selection: None,
            revealing: false,
            multi: Default::default(),
            documents: Default::default(),
            editor_focus: cx.focus_handle(),
            show_preview: false,
            markdown: None,
            viewport: Default::default(),
            dirs: HashMap::new(),
            monitor: None,
            file_status: Default::default(),
            selected_info: None,
            tree: vec![],
            tree_scroll: UniformListScrollHandle::default(),
            kind,
            visible: false,
            page: None,
            file_scope: false,
            git: git::Mode::History,
            git_panel: Default::default(),
        }
    }

    pub(crate) fn expanded_folders(&self) -> Vec<PathBuf> {
        self.dirs.keys().cloned().collect()
    }

    pub(crate) fn restore_folders(&mut self, paths: Vec<PathBuf>) {
        self.dirs.extend(
            paths
                .into_iter()
                .map(|p| (p, directory::Listing::default())),
        );
    }

    pub(crate) fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if !visible {
            self.menu = None;
            self.dropdown = Default::default();
            self.close_markdown(cx);
            match self.kind {
                Kind::Files => {
                    self.monitor = None;
                    self.file_status = Default::default();
                }
                Kind::Git if !self.git_panel.source_open() => {
                    self.git_panel.clear();
                    self.page = None;
                }
                _ => {}
            }
        }
        self.load_visible(cx);
    }

    fn load_visible(&mut self, cx: &mut Context<Self>) {
        if self.visible {
            match self.kind {
                Kind::Files if self.dirs.is_empty() => self.expand(self.root.clone(), cx),
                Kind::Files if self.monitor.is_none() => self.sync_watches(cx),
                Kind::Git if self.page.is_none() => self.load_page(self.git.view(), cx),
                Kind::Editor if self.page.is_none() => self.load_page(View::Code, cx),
                _ => {}
            }
        }
        cx.notify();
    }

    fn choose(&mut self, item: Entry, cx: &mut Context<Self>) {
        if item.is_dir {
            self.selection = Some(item.path.clone());
            if self
                .dirs
                .get(&item.path)
                .is_none_or(|dir| dir.message.is_some())
            {
                self.expand(item.path, cx);
            } else {
                self.dirs.retain(|dir, _| !dir.starts_with(&item.path));
                self.sync_watches(cx);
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
        // Files may have followed a different terminal since this tab opened.
        let root = path
            .parent()
            .filter(|_| path.is_absolute() && !path.starts_with(&self.root))
            .unwrap_or(&self.root)
            .to_owned();
        self.preview_document(root, path, None, cx);
    }

    fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.kind == Kind::Editor {
            self.open_location(self.root.clone(), path, None, 0, cx);
        } else {
            self.request_file(path, false, None, cx);
        }
    }

    fn request_file(
        &mut self,
        path: PathBuf,
        pinned: bool,
        location: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) {
        self.selection = Some(path.clone());
        self.multi.clear();
        cx.emit(OpenFile {
            root: self.root.clone(),
            path,
            pinned,
            location,
        });
        cx.notify();
    }

    pub(crate) fn receive_file(&mut self, file: OpenFile, cx: &mut Context<Self>) {
        self.preview_document(file.root, file.path, file.location, cx);
        if file.pinned {
            self.keep_document(cx);
        }
    }

    pub(crate) fn git_file(&mut self, file: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.file != file {
            self.file = file;
            if self.file_scope {
                self.file_scope = self
                    .file
                    .as_ref()
                    .is_some_and(|p| p.starts_with(&self.root));
                self.reset_git();
                self.load_visible(cx);
            }
            cx.notify();
        }
    }

    fn load_page(&mut self, view: View, cx: &mut Context<Self>) {
        let kind = self.kind;
        if kind == Kind::Editor {
            if matches!(view, View::Pdf(_)) {
                self.viewport.scroll = Default::default();
                self.viewport.page_field = None;
            } else {
                self.viewport = Default::default();
            }
        }
        if kind == Kind::Editor && self.file.is_none() {
            // Without a file, Editor is a new document.
            let edit = self.new_editor(data::Source::blank(), None, None, cx);
            self.page = Some(Load::Ready(Page::Editor(Box::new(edit))));
            return;
        }
        let auto = !matches!(view, View::Encoded(_));
        let file = if kind == Kind::Editor || self.file_scope {
            let Some(path) = self.file.clone() else {
                return;
            };
            Some(path)
        } else {
            None
        };
        let root = if kind == Kind::Editor {
            self.documents.root.clone()
        } else {
            self.root.clone()
        };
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
                            // Loading a Markdown file again keeps the chosen mode.
                            views.show_preview = auto && views.show_preview && views.markdown_file()
                                || auto && matches!(doc.inspection, Some(ref i) if !matches!(i, inspection::Inspection::Description(_)));
                        }
                        if let Some(source) = doc.source.take() {
                            let edit = views.new_editor(source, doc.inspection, None, cx);
                            Load::Ready(Page::Editor(Box::new(edit)))
                        } else {
                            let scroll = UniformListScrollHandle::new();
                            Load::Ready(Page::Preview(Box::new(Preview {
                                doc,
                                widest,
                                scroll,
                                copied: None,
                            })))
                        }
                    }
                    Err(error) => Load::Message(error),
                };
                views.page = Some(state);
                if kind == Kind::Editor {
                    views.jump_to_location(cx);
                }
                cx.notify();
            });
        });
        self.page = Some(Load::Pending { _task: task });
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.kind == Kind::Files {
            self.clear_dirs();
        }
        self.page = None;
        self.load_visible(cx);
    }

    fn collapse_folders(&mut self, cx: &mut Context<Self>) {
        self.dirs.retain(|dir, _| dir == &self.root);
        self.sync_watches(cx);
        self.rebuild_tree();
        self.tree_scroll = Default::default();
        cx.notify();
    }

    fn toolbar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        match self.kind {
            Kind::Files => self.browser_bar(ui, cx),
            Kind::Git => self.git_toolbar(ui, cx),
            Kind::Editor => self.editor_bar(ui, cx),
        }
    }

    fn tree_row(&self, index: usize, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let (depth, entry) = &self.tree[index];
        let selected = self.selection.as_ref() == Some(&entry.path) || self.multi.contains(entry);
        let expanded = self.dirs.contains_key(&entry.path);
        let mut label = filename(&entry.path);
        if let Some(dir) = self.dirs.get(&entry.path)
            && dir.complete
            && dir.message.is_none()
            && dir.entries.is_empty()
        {
            label.push_str(tr("  (empty)"));
        }
        let relative = entry.path.strip_prefix(&self.root).unwrap_or(&entry.path);
        let item = entry.clone();
        div()
            .id(("entry", index))
            .map(|r| {
                let items = self.multi.batch(entry);
                let label = if items.len() > 1 {
                    msg("{} selected", &[&items.len()])
                } else {
                    filename(&entry.path)
                };
                crate::tabs::draggable(r, items, label)
            })
            .when(entry.is_dir, |r| {
                Self::drop_folder(r, entry.path.clone(), ui, cx)
            })
            .when(
                transfer::Clip::get(cx).is_some_and(|clip| clip.is_cut(entry)),
                |r| r.opacity(0.55),
            )
            .when(label.width() + depth * 2 > 18, |row| {
                row.tooltip(tip(display_path(relative)))
            })
            .h(crate::theme::pane_text(cx).max(px(17.)) + px(4.))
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
                cx,
            )))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let item = item.clone();
                    move |v, e: &gpui::MouseDownEvent, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        v.entry_menu(Some(item.as_ref().clone()), e.position, cx);
                    }
                }),
            )
            .child(div().min_w_0().flex_1().truncate().child(label))
            .children(self.file_status.badge(&entry.path, ui))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |views, event, _, cx| views.click_entry(&item, event, cx)))
    }

    fn files(&mut self, ui: UiColors, cx: &mut Context<Self>) -> Div {
        let mut pane = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Right, cx.listener(Self::root_menu));
        if let Some(text) = &self.notice {
            pane = pane.child(note(ui, text));
        }
        pane = pane.children(self.transfer_status(ui, cx));
        if self.tree.is_empty() {
            let text = match self.dirs.get(&self.root) {
                Some(dir) if dir.complete => dir
                    .message
                    .as_deref()
                    .unwrap_or_else(|| tr("This folder is empty.")),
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
        if let Some(error) = self.dirs.values().find_map(|dir| dir.message.as_deref()) {
            pane = pane.child(note(ui, error));
        }
        if self.multi.active() {
            return pane.child(self.multi.footer(ui, cx));
        }
        // Keep the bar without details too. Showing it later would cover the row
        // that a click or a reveal has just brought to the end of the list.
        let mut bar = status_bar(ui, cx).id("file-details").justify_between();
        if let Some(info) = self.file_details(cx)
            && let Some(path) = &self.selection
        {
            let mode = info.permissions();
            let mut label = format!("{}   {mode}", filename(path));
            if let Some(bytes) = info.bytes {
                label.push_str(&format!("   {bytes} B"));
            }
            bar = bar
                .tooltip(tip(label))
                .child(div().truncate().child(mode))
                .children(info.size().map(|size| div().flex_none().child(size)));
        }
        pane.child(bar)
    }

    fn page_row(
        &self,
        index: usize,
        page: &Preview,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let kind = self.kind;
        let row = &page.doc.rows[index];
        let item = div()
            .id(("line", index))
            .flex()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        let prefs = cx.global::<crate::theme::Preferences>();
        let colors = prefs.code();
        let light = Color(ui.field).is_light();
        let size = f32::from(prefs.editor_size);
        let mut item = item
            .h(px(git::row_height(size)))
            .items_center()
            .px_2()
            .text_size(px(size))
            .line_height(px(size + 6.))
            .whitespace_nowrap();
        if kind == Kind::Git {
            if row.text.starts_with("@@ ") {
                item = item.children(self.hunk_button(index, ui, cx));
            }
            if let Some(color) = git::line_background(&row.text, light) {
                item = item.bg(rgb(color));
            }
        }
        let split = kind == Kind::Git && self.git_panel.split;
        let content = if let Some(range) = page
            .doc
            .patch
            .as_ref()
            .and_then(|patch| patch.highlights[index].clone())
        {
            let bg = git::changed_background(&row.text, light);
            let ink = row.spans[0].1;
            item = item.text_color(colors.syntax.paint(ink, light));
            StyledText::new(row.text.clone()).with_highlights([(
                range,
                gpui::HighlightStyle {
                    background_color: Some(rgb(bg).into()),
                    ..Default::default()
                },
            )])
        } else {
            styled(row, light, colors.syntax)
        };
        item.hover(move |s| s.bg(rgb(ui.hover)))
            .when(page.copied == Some(index), |s| s.bg(rgb(ui.selected)))
            .when(split, |s| {
                s.w_full().overflow_hidden().tooltip(tip(row.text.clone()))
            })
            .child(div().flex_none().child(content))
            .on_click(cx.listener(move |views, _, _, cx| {
                if let Some(Load::Ready(Page::Preview(page))) = views.page.as_mut()
                    && let Some(row) = page.doc.rows.get(index)
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(row.copy_text()));
                    page.copied = Some(index);
                    cx.notify();
                }
            }))
    }

    fn document(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let kind = self.kind;
        let pane = div().flex_1().min_h_0().flex().flex_col();
        let state = self.page.as_ref();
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
        if let Some(preview) = &self.markdown {
            return pane
                .on_key_down(cx.listener(Self::markdown_key))
                .child(preview.clone());
        }
        let page = match state {
            None | Some(Load::Pending { .. }) => {
                return pane
                    .when_some(self.editor_focus(), |p, focus| p.track_focus(&focus))
                    .child(note(ui, tr("Loading…")));
            }
            Some(Load::Message(message)) => {
                return pane
                    .when_some(self.editor_focus(), |p, focus| p.track_focus(&focus))
                    .child(note(ui, message));
            }
            Some(Load::Ready(Page::Editor(edit))) => return edit.body(pane, ui, cx),
            Some(Load::Ready(Page::Preview(page))) => page,
        };
        let pane = pane.when_some(self.editor_focus(), |p, focus| p.track_focus(&focus));
        let doc = &page.doc;
        if let Some(history) = &doc.history {
            return self.history_list(pane, page, history, ui, cx);
        }
        if let Some(patch) = &doc.patch
            && (self.git_panel.files || (doc.rows.is_empty() && !patch.message.is_empty()))
        {
            return self.changed_files(pane, patch, page, ui, cx);
        }
        if doc.rows.is_empty() {
            return pane.child(note(
                ui,
                if kind == Kind::Git {
                    tr("No tracked changes for this selection.")
                } else {
                    tr("This file is empty.")
                },
            ));
        }
        let split = kind == Kind::Git && self.git_panel.split;
        let list = if split {
            self.split_patch(page.doc.patch.as_ref().expect("Git patch"), ui, cx)
        } else {
            uniform_list(
                "content",
                doc.rows.len(),
                cx.processor(move |views, range: std::ops::Range<usize>, _, cx| {
                    let Some(Load::Ready(Page::Preview(page))) = views.page.as_ref() else {
                        return Vec::new();
                    };
                    range.map(|i| views.page_row(i, page, ui, cx)).collect()
                }),
            )
            .with_width_from_item(page.widest)
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        }
        .track_scroll(&page.scroll)
        .flex_1()
        .min_h_0()
        .font(crate::fonts::Face::Editor.current(cx));
        let footer =
            status_bar(ui, cx).text_color(rgb(if doc.truncated { ui.warning } else { ui.muted }));
        let mut status = if let Some(i) = page.copied {
            msg("Copied line {}", &[&(i + 1)])
        } else {
            tr("Click a line to copy").into()
        };
        if doc.truncated {
            status.insert_str(0, tr("Partial preview  ·  "));
        }
        pane.child(list)
            .children(crate::scrollbar::vertical(&page.scroll, cx))
            .child(
                footer
                    .when_some(doc.patch.as_ref(), |footer, patch| {
                        footer
                            .child(self.diff_toggle(ui, cx))
                            .child(self.changed_files_button(patch, ui, cx))
                    })
                    .child(div().truncate().child(status)),
            )
    }

    pub(crate) fn render_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.kind;
        self.sync_markdown(cx);
        let prefs = cx.global::<crate::theme::Preferences>();
        let ui = prefs.colors().ui();
        let background = if kind == Kind::Editor && self.editing_text() {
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
            .font(crate::fonts::Face::Pane.current(cx))
            .text_size(crate::theme::pane_text(cx))
            .line_height(crate::theme::pane_text(cx) + px(4.))
            .text_color(rgb(ui.text))
            .when(kind == Kind::Editor, |s| {
                s.capture_key_down(cx.listener(Self::file_address_key))
            })
            .child(self.toolbar(ui, cx))
            .children(self.popup(cx))
            .when(kind == Kind::Editor, |s| {
                s.children(self.document_tabs(ui, cx))
            })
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
            } else if kind == Kind::Git && self.git_panel.source_open() {
                self.source_control(ui, cx)
            } else {
                self.document(ui, cx)
            })
            .when(kind == Kind::Editor, |pane| {
                if let Some(Load::Ready(page)) = self.page.as_ref()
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

pub(crate) fn filename(path: &Path) -> String {
    display_path(Path::new(path.file_name().unwrap_or(path.as_os_str())))
}

/// The name of a document, which has no file until it is first saved.
pub(crate) fn document_name(file: Option<&Path>) -> String {
    file.map_or_else(|| tr("Untitled").into(), filename)
}

pub(crate) fn display_path(path: &Path) -> String {
    path.to_string_lossy().replace(char::is_control, "�")
}

fn status_bar(ui: UiColors, cx: &gpui::App) -> Div {
    let prefs = cx.global::<crate::theme::Preferences>();
    prefs
        .status_bar(strip(ui, cx))
        .h(px(prefs.bar_height()))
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
        .text_size(crate::theme::pane_text(cx))
        .bg(rgb(ui.panel))
        .border_color(rgb(ui.border))
}

fn button(ui: UiColors, label: &'static str, active: bool) -> Stateful<Div> {
    crate::button::button(label, tr(label))
        .px(px(7.))
        .h(px(23.))
        .min_w_0()
        .flex()
        .items_center()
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
    let rows = ["e\u{301}".repeat(80), "x".repeat(100), "中".repeat(70)].map(|text| Row {
        text,
        ..Default::default()
    });
    assert_eq!(widest_row(&rows[..2]), Some(1));
    assert_eq!(widest_row(&rows), Some(2));
}
