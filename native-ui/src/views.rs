//! Local project views. Selection belongs to the window, not a PTY.
pub(crate) mod animation;
mod archive;
mod band;
pub(crate) mod bookmarks;
mod browser;
mod capture;
mod checksums;
mod columns;
pub(crate) use columns::show_time;
pub(crate) mod control;
pub(crate) mod data;
mod directory;
mod drop;
mod dropdown;
mod edit;
mod explorer;
mod facts;
mod find;
mod follow;
mod git;
mod hex;
pub(crate) mod host;
pub(crate) mod icons;
mod image;
pub(crate) use image::{
    CHECK_SVG, Failure as ImageFailure, check_svg, fits, fonts as system_fonts, frames,
    swap_channels,
};
mod inspection;
pub(crate) mod instances;
mod loader;
mod look;
pub(crate) use look::{Look, Mode};
mod markdown;
pub(crate) use edit::Stamp;
pub(crate) use instances::{editor_views, files_views, git_views};
pub(crate) use markdown::{Event as MarkdownEvent, Preview as MarkdownPreview};
mod media;
mod multi;
pub(crate) use drop::offered;
pub(crate) use multi::Batch;
mod navigation;
pub(crate) use navigation::{resolve, typed};
mod order;
mod outline;
mod place;
pub(crate) mod player;
pub(crate) mod project;
mod properties;
pub(crate) mod recent_files;
mod stats;
mod summary;
mod thumbnails;
pub(crate) use thumbnails::{
    Thumb as ChatPicture, chat as chat_picture, close_chat as close_chat_pictures, has_preview,
    is_picture, is_video, redraw_chat as redraw_chat_pictures, whole_chat as whole_chat_picture,
    whole_file as whole_picture,
};
mod transfer;
pub(crate) use transfer::relocated;

use crate::{
    i18n::{msg, tr},
    platform::process,
    tabs::tip,
    theme::{Color, UiColors},
};
use data::{Document, Entry, Row, View};
use gpui::{
    AnyElement, ClipboardItem, Context, Div, EventEmitter, FocusHandle, Hsla,
    ListHorizontalSizingBehavior, MouseButton, Pixels, Stateful, StyledText, Task,
    UniformListScrollHandle, div, prelude::*, px, rgb, uniform_list,
};
use std::{
    borrow::Cow,
    cell::Cell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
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
    /// The details of a commit above its patch.
    details: gpui::ScrollHandle,
    /// The files of a commit, which can cover the patch.
    list: gpui::ScrollHandle,
    copied: Option<usize>,
    /// The selected row: first those of the message, then the patch.
    line: git::Cursor<usize>,
    /// The same in the list of files.
    file: git::Cursor<usize>,
}

impl Preview {
    fn new(doc: Document, widest: Option<usize>) -> Self {
        Self {
            doc,
            widest,
            scroll: UniformListScrollHandle::new(),
            details: Default::default(),
            list: Default::default(),
            copied: None,
            line: Default::default(),
            file: Default::default(),
        }
    }

    /// Whether something is missing, and what a click does or did.
    fn status(&self, ui: UiColors) -> Div {
        let mut status = if let Some(i) = self.copied {
            msg("Copied line {}", &[&(i + 1)])
        } else {
            tr("Click a line to copy").into()
        };
        let mut color = ui.muted;
        if self.doc.truncated {
            status.insert_str(0, tr("Partial preview  ·  "));
            color = ui.warning;
        }
        div()
            .text_color(rgb(color))
            .truncate()
            .child(crate::speech::text(status))
    }

    /// Rows of the message above the patch.
    fn details_count(&self) -> usize {
        let patch = self.doc.patch.as_ref();
        patch.map_or(0, |patch| patch.message.len())
    }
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

/// How Files hands a file to Editor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Open {
    /// Show it. Files keeps the keyboard, so that Delete, F2 or typed text
    /// never reach the document.
    Preview,
    /// Go to Editor.
    Go,
    /// Go to Editor and keep the document's tab.
    Keep,
}

#[derive(Clone)]
pub(crate) struct OpenFile {
    pub root: PathBuf,
    pub path: PathBuf,
    pub how: Open,
    pub location: Option<(usize, data::Column)>,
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
    archives: Vec<archive::Job>,
    moved: Option<transfer::Moved>,
    drag: Option<drop::Drag>,
    pub(crate) follow: Follow,
    /// Somebody chose `follow` since the pane last looked at it.
    pub(crate) follow_asked: bool,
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
    ignoring: directory::Refresh,
    selected_info: Option<directory::Selected>,
    tree: Vec<(usize, Arc<Entry>)>,
    tree_scroll: UniformListScrollHandle,
    pub(crate) look: Look,
    counts: directory::Counts,
    /// The order that a background task is applying.
    sorting: Option<(look::Order, Task<()>)>,
    saving: Option<Task<()>>,
    /// The list as it was last drawn: its width, and its rows or lines of icons.
    width: Rc<Cell<Pixels>>,
    lines: usize,
    band: Option<band::Band>,
    filter: Option<find::Filter>,
    typed: find::Typed,
    space: Option<explorer::Space>,
    place: Option<place::Place>,
    line: project::Line,
    /// Has the keyboard while the tree is in use.
    pub(crate) pane_focus: Option<gpui::FocusHandle>,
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
        cx.observe_global::<bookmarks::Bookmarks>(|_, cx| cx.notify())
            .detach();
        Self {
            nav: navigation::Navigation::new(&root, cx),
            editor_target: None,
            changing: None,
            archives: Vec::new(),
            follow_asked: false,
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
            moved: None,
            drag: None,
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
            ignoring: Default::default(),
            selected_info: None,
            tree: vec![],
            tree_scroll: UniformListScrollHandle::default(),
            look: cx.global::<crate::theme::Preferences>().files.clone(),
            counts: Default::default(),
            sorting: None,
            saving: None,
            width: Default::default(),
            lines: 0,
            band: None,
            filter: None,
            typed: Default::default(),
            space: None,
            place: None,
            line: Default::default(),
            pane_focus: None,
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
        self.recheck_place();
        if !visible {
            self.documents.plays = false;
            self.menu = None;
            self.close_folders(cx);
            self.close_recent_files(cx);
            self.dropdown = Default::default();
            self.close_markdown(cx);
            match self.kind {
                Kind::Files => {
                    self.monitor = None;
                    self.file_status = Default::default();
                    self.ignoring = Default::default();
                    // Showing the pane again lists and orders its folders.
                    self.sorting = None;
                    thumbnails::Thumbnails::close(cx);
                    facts::Facts::close(cx);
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
        match self.kind {
            Kind::Git => self.follow_repository(cx),
            Kind::Editor => self.follow_document(cx),
            Kind::Files => {}
        }
        if self.visible {
            match self.kind {
                Kind::Files if self.dirs.is_empty() => self.expand(self.root.clone(), cx),
                Kind::Files if self.monitor.is_none() => self.sync_watches(cx),
                Kind::Git if self.page.is_none() => self.load_page(self.git.view(), cx),
                Kind::Git => self.reload_stale(cx),
                Kind::Editor if self.page.is_none() => self.load_page(View::Code, cx),
                _ => {}
            }
        }
        cx.notify();
    }

    fn choose(&mut self, item: Entry, cx: &mut Context<Self>) {
        if item.is_dir {
            self.selection = Some(item.path.clone());
            if self.dirs.contains_key(&item.path) {
                self.close_folder(&item.path, cx);
            } else {
                self.expand(item.path, cx);
            }
        } else {
            self.request_file(item.path, Open::Preview, None, cx);
        }
        cx.notify();
    }

    fn close_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.dirs.retain(|dir, _| !dir.starts_with(path));
        self.sync_watches(cx);
        self.rebuild_tree();
        cx.notify();
    }

    pub(crate) fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// The folder that the shown file was opened from.
    pub(crate) fn file_root(&self) -> &Path {
        if self.kind == Kind::Editor && self.file.is_some() {
            &self.documents.root
        } else {
            &self.root
        }
    }

    pub(crate) fn restore_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        // Files may have followed a different terminal since this tab opened.
        let root = path
            .parent()
            .filter(|_| path.is_absolute() && !path.starts_with(&self.root))
            .unwrap_or(&self.root)
            .to_owned();
        self.place_document(root, path, None, cx);
    }

    fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.kind == Kind::Editor {
            self.open_location(self.root.clone(), path, None, 0, cx);
        } else {
            self.request_file(path, Open::Go, None, cx);
        }
    }

    fn request_file(
        &mut self,
        path: PathBuf,
        how: Open,
        location: Option<(usize, data::Column)>,
        cx: &mut Context<Self>,
    ) {
        self.selection = Some(path.clone());
        self.multi.clear();
        cx.emit(OpenFile {
            root: self.root.clone(),
            path,
            how,
            location,
        });
        cx.notify();
    }

    pub(crate) fn receive_file(&mut self, file: OpenFile, cx: &mut Context<Self>) {
        self.preview_document(file.root, file.path, file.location, cx);
        if file.how == Open::Keep {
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
                self.close_player(cx);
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
        let turned = matches!(view, View::Pdf(_));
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
        // The next page comes from the same PDF file.
        let converted = match self.page.as_ref() {
            Some(Load::Ready(page)) => page.inspection().and_then(|i| i.converted()),
            _ => None,
        };
        let cancel = process::CancelOnDrop::default();
        let canceled = cancel.flag();
        let ink = crate::theme::Theme::get(cx).ui().text;
        let job = cx.background_spawn(async move {
            let _converted = converted;
            process::cancelable(canceled, || {
                let branch = (kind == Kind::Git).then(|| data::git::branch(&root));
                let doc = match data::load_view(&root, file.as_deref(), view) {
                    Ok(doc) => doc,
                    Err(error) => return (branch, Err(error)),
                };
                if let Some(inspection::Inspection::Media { image, .. }) = &doc.inspection {
                    image.ink(ink);
                }
                let widest = widest_row(&doc.rows);
                (branch, Ok((doc, widest)))
            })
        });
        let task = cx.spawn(async move |this, cx| {
            // Dropping a superseded load also stops its helper process.
            let _cancel = cancel;
            let (branch, result) = job.await;
            let _ = this.update(cx, |views, cx| {
                let state = match result {
                    Ok((mut doc, widest)) => {
                        if kind == Kind::Editor {
                            // Loading a Markdown file again keeps the chosen mode.
                            let first = doc.inspection.as_ref().is_some_and(|i| i.first());
                            // Bytes under such a name have no preview.
                            let kept = views.show_preview
                                && views.markdown_file()
                                && doc.inspection.is_none();
                            views.show_preview = auto && (kept || first);
                        }
                        if let Some(inspection::Inspection::Media { image, .. }) = &doc.inspection
                            && !turned
                        {
                            views.viewport.start(image);
                        }
                        if let Some(source) = doc.source.take() {
                            let edit = views.new_editor(source, doc.inspection, None, cx);
                            Load::Ready(Page::Editor(Box::new(edit)))
                        } else {
                            Load::Ready(Page::Preview(Box::new(Preview::new(doc, widest))))
                        }
                    }
                    Err(error) => Load::Message(error),
                };
                views.page = Some(state);
                if kind == Kind::Editor {
                    views.find_live_video(cx);
                    views.jump_to_location(cx);
                    views.play_awaited(cx);
                }
                if let Some(branch) = branch {
                    views.set_head(branch, cx);
                }
                cx.notify();
            });
        });
        self.page = Some(Load::Pending { _task: task });
    }

    /// The photo does not wait for this.
    fn find_live_video(&mut self, cx: &mut Context<Self>) {
        self.viewport.live = None;
        self.viewport.search = None;
        let photo = matches!(&self.page, Some(Load::Ready(page)) if page.can_be_live());
        let Some(file) = self.file.clone().filter(|_| photo) else {
            return;
        };
        let cancel = process::CancelOnDrop::default();
        let canceled = cancel.flag();
        let root = self.documents.root.clone();
        let focus = self.editor_focus.clone();
        let job = cx.background_spawn(async move {
            process::cancelable(canceled, || data::live_video(&root, &file))
        });
        self.viewport.search = Some(cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let Some(video) = job.await else { return };
            let _ = this.update(cx, |views, cx| {
                // The photo can be in a tab behind by now.
                if let Some(viewport) = views.viewport_of(&focus) {
                    viewport.live = Some(video);
                    cx.notify();
                }
            });
        }));
    }

    /// Convert a text for which the preview was chosen.
    fn convert_shown(&mut self, cx: &mut Context<Self>) {
        if self.show_preview
            && let Some(Load::Ready(page)) = &self.page
            && matches!(page.inspection(), Some(inspection::Inspection::Convertible))
        {
            self.load_page(View::Pdf(1), cx);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.recheck_place();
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

    fn page_row(
        &self,
        index: usize,
        page: &Preview,
        reading: bool,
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
            if let Some(color) = git::line_background(&row.text, Color(ui.field)) {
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
            let bg = git::changed_background(&row.text, Color(ui.field));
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
        let place = page.details_count() + index;
        let selected = page.line.is(|&line| line == place);
        item.hover(move |s| s.bg(rgb(ui.hover)))
            .map(|item| {
                let item = item.aria_position_in_set(index);
                // Scrolling copies no text that nobody reads.
                let name = if reading { &*row.text } else { "" }.to_owned();
                if kind != Kind::Git {
                    return item
                        .role(gpui::Role::ListItem)
                        .aria_label(name)
                        .aria_selected(selected)
                        .when(selected, |s| s.bg(rgb(ui.selected)));
                }
                let hunk = !selected && self.in_current_hunk(index, page);
                git::selectable(item, name, selected, ui)
                    .when(hunk, |s| s.child(explorer::selection_bar(ui)))
            })
            .when(split, |s| {
                s.w_full().overflow_hidden().tooltip(tip(row.text.clone()))
            })
            .child(div().flex_none().child(content))
            .on_click(cx.listener(move |views, _, _, cx| views.copy_line(index, cx)))
    }

    fn copy_line(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(Load::Ready(Page::Preview(page))) = self.page.as_mut()
            && let Some(row) = page.doc.rows.get(index)
        {
            cx.write_to_clipboard(ClipboardItem::new_string(row.copy_text()));
            page.copied = Some(index);
            page.line.set(page.details_count() + index);
            cx.notify();
        }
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
            let content = preview.render(self, ui, cx);
            let error = match page {
                Page::Editor(edit) => edit.error_line(ui),
                Page::Preview(_) => None,
            };
            // The player gives the keyboard to its slider.
            if preview.in_player(self) {
                return pane.child(content).children(error);
            }
            let pane = pane.on_key_down(cx.listener(Self::photo_key));
            return self.viewer(pane.child(content).children(error));
        }
        if let Some(preview) = &self.markdown {
            return pane
                .on_key_down(cx.listener(Self::markdown_key))
                .child(div().flex_1().min_h_0().child(preview.clone()))
                .children(match state {
                    Some(Load::Ready(Page::Editor(edit))) => edit.error_line(ui),
                    _ => None,
                });
        }
        let page = match state {
            None | Some(Load::Pending { .. }) => {
                return self.viewer(pane.child(note(ui, tr("Loading…"))));
            }
            Some(Load::Message(message)) => {
                return self.viewer(pane.child(notice(ui, message)));
            }
            Some(Load::Ready(Page::Editor(edit))) => return edit.body(pane, ui, cx),
            Some(Load::Ready(Page::Preview(page))) => page,
        };
        let doc = &page.doc;
        if let Some(history) = &doc.history {
            return self.history_list(pane, page, history, ui, cx);
        }
        if let Some(patch) = &doc.patch
            && self.git_panel.lists_files(doc)
        {
            return self.changed_files(pane, patch, page, ui, cx);
        }
        if doc.rows.is_empty() {
            return self.viewer(pane.child(note(
                ui,
                if kind == Kind::Git {
                    tr("No tracked changes for this selection.")
                } else {
                    tr("This file is empty.")
                },
            )));
        }
        let split = kind == Kind::Git && self.git_panel.split;
        let list = if split {
            self.split_patch(page.doc.patch.as_ref().expect("Git patch"), ui, cx)
        } else {
            uniform_list(
                "content",
                doc.rows.len(),
                cx.processor(move |views, range: std::ops::Range<usize>, w, cx| {
                    let reading = w.is_a11y_active();
                    let Some(Load::Ready(Page::Preview(page))) = views.page.as_ref() else {
                        return Vec::new();
                    };
                    range
                        .map(|i| views.page_row(i, page, reading, ui, cx))
                        .collect()
                }),
            )
            .with_width_from_item(page.widest)
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        }
        .track_scroll(&page.scroll)
        .flex_1()
        .min_h_0()
        .font(crate::fonts::Face::Editor.current(cx));
        let details = doc.patch.as_ref().filter(|patch| !patch.message.is_empty());
        let pane = pane
            .children(details.map(|patch| {
                div()
                    .id("git-details")
                    .flex_none()
                    .max_h(gpui::relative(0.4))
                    .overflow_y_scroll()
                    .track_scroll(&page.details)
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(ui.border))
                    .children(git::details(&patch.message, &page.line, ui))
            }))
            .child(crate::speech::list(tr("Document"), doc.rows.len(), list))
            .children(crate::scrollbar::vertical(&page.scroll, cx))
            .children(details.and_then(|_| crate::scrollbar::vertical(&page.details, cx)))
            // Below the bytes of a file, the line of facts has the status too.
            .children((kind != Kind::Editor).then(|| {
                status_bar(ui, cx)
                    .when_some(doc.patch.as_ref(), |footer, patch| {
                        footer
                            .child(self.diff_toggle(ui, cx))
                            .child(self.changed_files_button(patch, ui, cx))
                    })
                    .child(page.status(ui))
            }));
        self.viewer(pane)
    }

    /// The pane of Editor that shows a file has the keyboard and says its name.
    /// Another one has its own place for that.
    fn viewer(&self, pane: Div) -> Div {
        let Some(focus) = self.editor_focus() else {
            return pane;
        };
        div().flex_1().min_h_0().flex().flex_col().child(
            pane.id("viewer")
                .role(gpui::Role::Group)
                .aria_label(document_name(self.file.as_deref()))
                .track_focus(&focus),
        )
    }

    pub(crate) fn render_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.kind;
        self.sync_markdown(cx);
        self.convert_shown(cx);
        self.follow_sound(cx);
        self.find_place(cx);
        self.translate_draft(cx);
        let prefs = cx.global::<crate::theme::Preferences>();
        let ui = prefs.colors().ui();
        let background = if kind == Kind::Editor && self.editing_text() {
            prefs.code().background.0
        } else {
            ui.field
        };
        div()
            .when_some(self.nav.recent.as_ref(), |pane, menu| menu.measure(pane))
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
            .children(self.folder_menu(cx))
            .children(self.nav.recent.as_ref().and_then(|menu| menu.render(cx)))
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
                            .child(crate::speech::news(error.clone())),
                    )
                })
            })
            .when(kind == Kind::Editor, |s| {
                s.children(self.archive_status(ui, cx))
            })
            .child(if kind == Kind::Files {
                self.files(ui, cx)
            } else if kind == Kind::Git && self.git_panel.source_open() {
                self.source_control(ui, cx)
            } else {
                self.document(ui, cx)
            })
            .when(kind == Kind::Editor, |pane| {
                pane.children(self.preview_error().map(|error| notice(ui, error)))
                    .children(self.facts_bar(ui, cx))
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
    let name = path.to_string_lossy().replace(char::is_control, "�");
    mark_directions(&name).into_owned()
}

/// Shows the invisible characters that change the direction of text, which can
/// make code or a file name read differently from what it is. Letters keep their
/// own direction. Use this only for drawing. A mark has as many bytes as its
/// character, so byte ranges fit both texts.
pub(crate) fn mark_directions(text: &str) -> Cow<'_, str> {
    let mark = |c| match c {
        '\u{61c}' => '¤',
        '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '⇄',
        c => c,
    };
    if text.is_ascii() || text.chars().all(|c| mark(c) == c) {
        return text.into();
    }
    text.chars().map(mark).collect()
}

#[test]
fn direction_marks_keep_letters_and_byte_ranges() {
    let plain = "let שלום = \"مرحبا\"; // 中文 e\u{301} 👨\u{200d}👩";
    assert!(matches!(mark_directions(plain), Cow::Borrowed(p) if p == plain));
    let hidden = "a\u{202e}b\u{2066}ש\u{200f}\u{61c}ب\u{2069}";
    let shown = mark_directions(hidden);
    assert_eq!(shown, "a⇄b⇄ש⇄¤ب⇄");
    let starts = |s: &str| s.char_indices().map(|(at, _)| at).collect::<Vec<_>>();
    assert_eq!(starts(&shown), starts(hidden));
    assert_eq!(
        filename(Path::new("/a/photo\u{202e}gpj.sh")),
        "photo⇄gpj.sh"
    );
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
    hinted(ui, label, "", active)
}

/// A button whose tooltip also says what the label means.
fn hinted(ui: UiColors, label: &'static str, hint: &str, active: bool) -> Stateful<Div> {
    let text = if hint.is_empty() {
        tr(label).to_owned()
    } else {
        format!("{}  ·  {hint}", tr(label))
    };
    crate::button::button(label, tr(label))
        .px(px(7.))
        .min_h(px(23.))
        .min_w_0()
        .flex()
        .items_center()
        .tooltip(tip(text))
        .rounded_md()
        .bg(rgb(ui.control))
        .text_color(rgb(ui.text))
        .hover(move |s| s.bg(rgb(ui.hover)))
        .when(active, |s| s.bg(rgb(ui.selected)).text_color(rgb(ui.link)))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .child(div().min_w_0().truncate().child(tr(label)))
}

#[track_caller]
fn note(ui: UiColors, message: &str) -> Div {
    div()
        .p_3()
        .text_color(rgb(ui.muted))
        .whitespace_normal()
        .child(crate::speech::text(message.to_owned()))
}

/// A note that is read once, such as the reason for a failure.
#[track_caller]
fn notice(ui: UiColors, message: &str) -> Div {
    div()
        .p_3()
        .text_color(rgb(ui.muted))
        .whitespace_normal()
        .child(crate::speech::news(message.to_owned()))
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
