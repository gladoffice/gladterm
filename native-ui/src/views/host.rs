//! Files on the host of an SSH session: a tree and the start of text files.
//! This is not one of the [`Views`](super::Views). They work on local paths, and
//! one forgotten check would change a local file under the name of a remote one.
//! Each action has its own connection, so nothing runs on the host in between.
use super::{chevron, data, explorer, icons, note, notice, status_bar, tip};
use crate::{
    button::button,
    i18n::{msg, tr},
    tabs::{Route, path_end},
    theme::{Color, UiColors},
    wire::{
        SessionList,
        host::{Files, HostFolder, HostPath, Listing, Start},
    },
};
use gladterm_control::files::{Entry, Kind};
use gpui::{
    ClipboardItem, Context, Div, FocusHandle, KeyDownEvent, ListHorizontalSizingBehavior,
    Modifiers, MouseButton, Role, ScrollStrategy, Stateful, Task, UniformListScrollHandle, Window,
    div, prelude::*, px, rgb, uniform_list,
};
use std::{
    collections::{BTreeSet, HashMap},
    io,
    path::Path,
    sync::Arc,
};

/// Where a load begins.
enum Place {
    /// The project of a session, or else its folder.
    Session(String, u64),
    Folder(HostFolder),
}

struct Line {
    path: HostPath,
    entry: Entry,
    depth: usize,
}

struct Shown {
    path: HostPath,
    size: Option<u64>,
    state: State,
}

enum State {
    Loading(#[allow(dead_code)] Task<()>),
    Message(String),
    Text {
        page: data::Plain,
        scroll: UniformListScrollHandle,
        note: Option<&'static str>,
    },
}

pub(crate) struct HostView {
    route: Route,
    host: Arc<str>,
    /// Whose project to show, by the instance of its service and its number.
    session: (String, u64),
    pub(crate) focus: FocusHandle,
    folder: Option<HostFolder>,
    /// The open folders, also those that still load.
    open: BTreeSet<HostPath>,
    lists: HashMap<HostPath, Listing>,
    lines: Vec<Line>,
    selected: Option<HostPath>,
    scroll: UniformListScrollHandle,
    /// Dropping it closes the connection, which ends the helper on the host.
    loading: Option<Task<()>>,
    notice: Option<String>,
    /// The last load did not reach the host.
    pub(crate) lost: bool,
    file: Option<Shown>,
}

type Loaded = (HostFolder, Vec<(HostPath, io::Result<Listing>)>);

/// Whether the host itself refused, and the connection goes on.
fn refused(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Other
}

/// List folders. Only the first one if this turns out to be another place than
/// the `known` one.
async fn load(
    route: Route,
    place: Place,
    known: Option<HostFolder>,
    paths: Vec<HostPath>,
    dial: bool,
) -> io::Result<Loaded> {
    if dial {
        // Only this knows why SSH fails.
        let failed = |e: io::Error| io::Error::new(io::ErrorKind::NotConnected, e.to_string());
        route.ensure().await.map_err(failed)?;
    }
    let (mut files, folder) = match place {
        Place::Folder(folder) => (open(&route, &folder).await?, folder),
        Place::Session(instance, id) => {
            let folder = project(&route, &instance, id).await?;
            Files::open(route.path(), &folder).await?
        }
    };
    let paths = if known.as_ref() == Some(&folder) {
        paths
    } else {
        vec![HostPath::default()]
    };
    let mut lists = Vec::new();
    for path in paths {
        match files.list(&path).await {
            Err(e) if !refused(&e) => return Err(e),
            list => lists.push((path, list)),
        }
    }
    Ok((folder, lists))
}

/// Open a folder that has been open before. A link could have taken its place.
async fn open(route: &Route, folder: &HostFolder) -> io::Result<Files> {
    let (files, found) = Files::open(route.path(), folder).await?;
    if found != *folder {
        let folder = folder.text(&HostPath::default());
        let gone = msg("The folder {} no longer exists.", &[&folder]);
        return Err(io::Error::other(gone));
    }
    Ok(files)
}

async fn project(route: &Route, instance: &str, id: u64) -> io::Result<HostFolder> {
    let list = SessionList::named(route.path()).await?;
    if list.instance != instance {
        return Err(io::Error::other(
            "Service changed. Reconnect this tab before opening a session.",
        ));
    }
    let entry = list.entries.iter().find(|entry| entry.id == id);
    let folder = entry.and_then(|entry| entry.project());
    let folder = folder.map_or("/", String::as_str);
    HostFolder::new(folder).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

async fn read(
    route: Route,
    folder: HostFolder,
    path: HostPath,
) -> io::Result<(Start, Option<data::Plain>)> {
    let mut files = open(&route, &folder).await?;
    let start = files.read(&path, |part| data::plain(part, true).is_some());
    let start = start.await?;
    // Nothing came of a file that is no text, but an empty one is.
    let text = !start.bytes.is_empty() || start.size == 0;
    let page = text.then(|| data::plain(&start.bytes, start.partial));
    Ok((start, page.flatten()))
}

/// Never let a name of the host hide or reorder what stands beside it.
fn plain(name: &str) -> String {
    super::mark_directions(&name.replace(char::is_control, "�")).into_owned()
}

impl HostView {
    pub(crate) fn new(route: Route, host: Arc<str>, cx: &mut Context<Self>) -> Self {
        Self {
            route,
            host,
            session: Default::default(),
            focus: cx.focus_handle(),
            folder: None,
            open: BTreeSet::new(),
            lists: HashMap::new(),
            lines: Vec::new(),
            selected: None,
            scroll: Default::default(),
            loading: None,
            notice: None,
            lost: false,
            file: None,
        }
    }

    pub(crate) fn route(&self) -> &Route {
        &self.route
    }

    /// Show the project of a session. What is open stays if it is the same one.
    pub(crate) fn show_session(&mut self, instance: String, id: u64, cx: &mut Context<Self>) {
        self.session = (instance.clone(), id);
        let paths = self.open.iter().cloned().collect();
        self.load(Place::Session(instance, id), paths, false, None, cx);
    }

    /// Only this connects again, because the user asked for it.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let place = match self.folder.clone() {
            Some(folder) => Place::Folder(folder),
            None => Place::Session(self.session.0.clone(), self.session.1),
        };
        self.open.insert(HostPath::default());
        let paths = self.open.iter().cloned().collect();
        self.load(place, paths, true, None, cx);
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        if let Some((above, name)) = self.folder.as_ref().and_then(HostFolder::up) {
            self.load(Place::Folder(above), vec![], false, Some(name), cx);
        }
    }

    fn load_missing(&mut self, cx: &mut Context<Self>) {
        let listed = |path: &&HostPath| !self.lists.contains_key(*path);
        let paths: Vec<_> = self.open.iter().filter(listed).cloned().collect();
        if let Some(folder) = self.folder.clone()
            && !paths.is_empty()
            && self.loading.is_none()
        {
            self.load(Place::Folder(folder), paths, false, None, cx);
        }
    }

    fn load(
        &mut self,
        place: Place,
        paths: Vec<HostPath>,
        dial: bool,
        select: Option<HostPath>,
        cx: &mut Context<Self>,
    ) {
        let work = load(self.route.clone(), place, self.folder.clone(), paths, dial);
        let work = cx.background_spawn(work);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |view, cx| {
                view.loading = None;
                view.loaded(result, dial, select, cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn loaded(
        &mut self,
        result: io::Result<Loaded>,
        dial: bool,
        select: Option<HostPath>,
        cx: &mut Context<Self>,
    ) {
        self.lost = result.as_ref().is_err_and(|e| !refused(e));
        self.notice = None;
        let (folder, lists) = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                // What was read before stays.
                self.notice = Some(self.explain(&error));
                self.open.retain(|path| self.lists.contains_key(path));
                return;
            }
        };
        if self.folder.as_ref() != Some(&folder) {
            self.folder = Some(folder);
            self.open = BTreeSet::from([HostPath::default()]);
            self.lists.clear();
            self.selected = None;
            self.file = None;
            self.scroll = Default::default();
        }
        for (path, list) in lists {
            match list {
                Ok(list) => _ = self.lists.insert(path, list),
                Err(error) => {
                    let label = self.label(&path);
                    let error = self.explain(&error);
                    self.notice = Some(msg("Cannot list {}. {}", &[&label, &error]));
                    self.close(&path);
                }
            }
        }
        self.arrange();
        if select.is_some() {
            self.selected = select;
            self.reveal();
        }
        if dial && let Some(file) = &self.file {
            self.read(file.path.clone(), cx);
        }
        self.load_missing(cx);
    }

    fn explain(&self, error: &io::Error) -> String {
        if error.kind() == io::ErrorKind::TimedOut {
            return msg("The folder on {} does not respond.", &[&self.host]);
        }
        let text = error.to_string();
        if error.kind() == io::ErrorKind::NotConnected {
            return plain(&text);
        }
        if !refused(error) {
            return tr("Disconnected. Restore the connection and press F5 to reconnect.").into();
        }
        if text.starts_with("unknown variant `files`") {
            return msg(
                "GladTerm on {} is too old to show files. Update it there and restart its service when your terminals allow it.",
                &[&self.host],
            );
        }
        tr(&plain(&text)).to_owned()
    }

    fn close(&mut self, path: &HostPath) {
        self.open.retain(|other| !other.within(path));
        self.lists.retain(|other, _| !other.within(path));
    }

    fn arrange(&mut self) {
        fn add(
            lines: &mut Vec<Line>,
            lists: &HashMap<HostPath, Listing>,
            folder: &HostPath,
            depth: usize,
        ) {
            for entry in lists.get(folder).into_iter().flat_map(|list| &list.entries) {
                let path = folder.join(&entry.name);
                lines.push(Line {
                    path: path.clone(),
                    entry: entry.clone(),
                    depth,
                });
                if entry.kind == Kind::Folder {
                    add(lines, lists, &path, depth + 1);
                }
            }
        }
        self.lines.clear();
        add(&mut self.lines, &self.lists, &HostPath::default(), 0);
    }

    fn label(&self, path: &HostPath) -> String {
        let folder = self.folder.as_ref();
        let path = folder.map(|folder| plain(&folder.text(path)));
        format!("{}:{}", self.host, path.unwrap_or_default())
    }

    fn position(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.lines.iter().position(|line| line.path == *selected)
    }

    fn reveal(&self) {
        if let Some(at) = self.position() {
            self.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    fn select(&mut self, at: usize, cx: &mut Context<Self>) {
        self.selected = self.lines.get(at).map(|line| line.path.clone());
        self.reveal();
        cx.notify();
    }

    fn fold(&mut self, at: usize, open: bool, cx: &mut Context<Self>) {
        let path = self.lines[at].path.clone();
        if open {
            self.open.insert(path);
        } else {
            // Nobody waits for this folder any more.
            if self.open.contains(&path) && !self.lists.contains_key(&path) {
                self.loading = None;
            }
            self.close(&path);
            self.arrange();
        }
        self.load_missing(cx);
        cx.notify();
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        self.select(at, cx);
        let Some(Line { path, entry, .. }) = self.lines.get(at) else {
            return;
        };
        match entry.kind {
            Kind::Folder => self.fold(at, !self.open.contains(path), cx),
            // The host says why it does not open a link or a pipe.
            _ => self.read(path.clone(), cx),
        }
    }

    fn read(&mut self, path: HostPath, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let work = cx.background_spawn(read(self.route.clone(), folder, path.clone()));
        let task = cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |view, cx| {
                let error = result.as_ref().err().map(|error| view.explain(error));
                if let Some(file) = &mut view.file {
                    file.size = result.as_ref().ok().map(|(start, _)| start.size);
                    file.state = match result {
                        Err(_) => State::Message(error.unwrap()),
                        Ok((_, None)) => {
                            State::Message(tr("No preview for files on a host yet.").into())
                        }
                        Ok((start, Some(page))) => State::Text {
                            scroll: Default::default(),
                            note: if start.changed {
                                Some(tr("The file changed. Refresh to reopen it."))
                            } else if start.partial || page.clipped {
                                Some(tr("Partial"))
                            } else {
                                None
                            },
                            page,
                        },
                    };
                }
                cx.notify();
            });
        });
        self.file = Some(Shown {
            path,
            size: None,
            state: State::Loading(task),
        });
        cx.notify();
    }

    fn copy_path(&self, cx: &mut Context<Self>) {
        let path = self.selected.clone().unwrap_or_default();
        if let Some(folder) = &self.folder {
            cx.write_to_clipboard(ClipboardItem::new_string(folder.text(&path)));
        }
    }

    /// Escape goes on to the window if no file is open.
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let copy = Modifiers::secondary_key(cx);
        let last = self.lines.len().saturating_sub(1);
        let at = self.position();
        match (e.keystroke.key.as_str(), at) {
            ("c", _) if e.keystroke.modifiers == copy => self.copy_path(cx),
            _ if e.keystroke.modifiers != Modifiers::default() => return,
            ("escape", _) if self.file.is_some() => {
                self.file = None;
                cx.notify();
            }
            ("f5", _) if !e.is_held => self.refresh(cx),
            ("backspace", _) if !e.is_held => self.up(cx),
            ("down", at) => self.select(at.map_or(0, |at| (at + 1).min(last)), cx),
            ("up", at) => self.select(at.map_or(0, |at| at.saturating_sub(1)), cx),
            ("home", _) => self.select(0, cx),
            ("end", _) => self.select(last, cx),
            ("enter", Some(at)) if !e.is_held => self.choose(at, cx),
            ("right", Some(at)) if self.lines[at].entry.kind == Kind::Folder => {
                self.fold(at, true, cx);
            }
            ("left", Some(at)) if self.open.contains(&self.lines[at].path) => {
                self.fold(at, false, cx);
            }
            ("left", Some(at)) => {
                let depth = self.lines[at].depth;
                let above = self.lines[..at].iter().rposition(|line| line.depth < depth);
                self.select(above.unwrap_or(at), cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn row(&self, at: usize, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let line = &self.lines[at];
        let folder = line.entry.kind == Kind::Folder;
        let open = self.open.contains(&line.path);
        let selected = self.selected.as_ref() == Some(&line.path);
        let name = plain(&line.entry.name);
        let path = line.path.clone();
        div()
            .id(("host-entry", at))
            .role(Role::TreeItem)
            .aria_label(name.clone())
            .aria_level(line.depth)
            .aria_position_in_set(at)
            .aria_selected(selected)
            .when(selected, |row| row.aria_active_descendant())
            .when(folder, |row| row.aria_expanded(open))
            .h(explorer::row_height(cx))
            .w_full()
            .flex()
            .items_center()
            .pl(px(10. + line.depth as f32 * 14.))
            .pr_2()
            .cursor_pointer()
            .hover(move |row| row.bg(rgb(ui.hover)))
            .when(selected, |row| {
                row.bg(rgb(ui.selected))
                    .text_color(rgb(ui.link))
                    .child(explorer::selection_bar(ui))
            })
            .on_click(cx.listener(move |view, _, _, cx| {
                // The rows can have moved since they were drawn.
                let at = view.lines.iter().position(|line| line.path == path);
                if let Some(at) = at {
                    view.choose(at, cx);
                }
            }))
            .child(
                div()
                    .w(px(16.))
                    .flex_none()
                    .when(folder, |d| d.child(chevron(open, ui.muted))),
            )
            .child(div().mr(px(6.)).flex_none().child(icons::entry(
                // The theme only compares the name.
                Path::new(&line.entry.name),
                folder,
                open,
                Color(ui.panel).is_light(),
                cx,
            )))
            .child(div().min_w_0().truncate().child(name))
            .when(line.entry.kind == Kind::Link, |row| {
                let mark = crate::icon!("link", 12.).text_color(rgb(ui.muted));
                row.child(mark.ml_1().flex_none())
            })
    }

    fn tool(
        id: &'static str,
        icon: Div,
        hint: String,
        ui: UiColors,
        cx: &Context<Self>,
        run: fn(&mut Self, &mut Context<Self>),
    ) -> Stateful<Div> {
        button(id, hint.clone())
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .text_color(rgb(ui.muted))
            .hover(move |s| s.bg(rgb(ui.hover)))
            .tooltip(tip(hint))
            .child(icon)
            .on_click(cx.listener(move |view, _, _, cx| run(view, cx)))
    }

    fn bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let label = self.label(&HostPath::default());
        let above = self.folder.as_ref().is_some_and(|f| f.up().is_some());
        let up = crate::icon!("arrow-up", 15.);
        let again = crate::icon!("rotate-cw", 15.);
        let copy = crate::icon!("copy", 15.);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(rgb(ui.border))
            .child(
                div()
                    .id("host-folder")
                    .flex_1()
                    .min_w_0()
                    .tooltip(tip(label.clone()))
                    .child(path_end(label)),
            )
            .when(above, |bar| {
                let hint = tr("Parent folder").into();
                bar.child(Self::tool("host-up", up, hint, ui, cx, Self::up))
            })
            .child(Self::tool(
                "host-refresh",
                again,
                format!("{}    F5", tr("Refresh")),
                ui,
                cx,
                Self::refresh,
            ))
            .child(Self::tool(
                "host-copy",
                copy,
                tr("Copy path").into(),
                ui,
                cx,
                |view, cx| view.copy_path(cx),
            ))
    }

    fn tree(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let pane = div().flex_1().min_h_0().flex().flex_col();
        if self.lines.is_empty() {
            let text = if self.lists.contains_key(&HostPath::default()) {
                tr("This folder is empty.")
            } else {
                ""
            };
            return pane.child(note(ui, text));
        }
        let rows = uniform_list(
            "host-tree",
            self.lines.len(),
            cx.processor(move |view, range: std::ops::Range<usize>, _, cx| {
                let rows = range.filter(|at| *at < view.lines.len());
                rows.map(|at| view.row(at, ui, cx)).collect()
            }),
        );
        pane.child(
            div()
                .id("host-entries")
                .role(Role::Tree)
                .aria_label(tr("Files"))
                .aria_size_of_set(self.lines.len())
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(rows.track_scroll(&self.scroll).flex_1().min_h_0()),
        )
        .children(crate::scrollbar::vertical(&self.scroll, cx))
    }

    fn preview(&self, file: &Shown, ui: UiColors, cx: &Context<Self>) -> Div {
        let size = file.size.map(data::byte_size);
        let close = crate::icon!("x", 15.);
        let pane = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(rgb(ui.border));
        let mut bar = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .child(path_end(self.label(&file.path)).flex_1())
            .children(size.map(|size| {
                let size = crate::speech::text(size);
                div().flex_none().text_color(rgb(ui.muted)).child(size)
            }));
        if let State::Text { .. } = file.state {
            let copy = crate::icon!("copy", 15.);
            let hint = tr("Copy").into();
            bar = bar.child(Self::tool("host-text", copy, hint, ui, cx, |view, cx| {
                if let Some(Shown {
                    state: State::Text { page, .. },
                    ..
                }) = &view.file
                {
                    let text = page.text.clone();
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }));
        }
        let hint = tr("Close").into();
        let bar = bar.child(Self::tool("host-close", close, hint, ui, cx, |view, cx| {
            view.file = None;
            cx.notify();
        }));
        let pane = pane.child(bar);
        let (page, scroll, remark) = match &file.state {
            State::Loading(_) => return pane.child(note(ui, tr("Loading…"))),
            State::Message(text) => return pane.child(notice(ui, text)),
            State::Text { page, scroll, note } => (page, scroll, note),
        };
        if page.rows() == 0 {
            return pane.child(note(ui, tr("This file is empty.")));
        }
        let prefs = cx.global::<crate::theme::Preferences>();
        let height = px(f32::from(prefs.editor_size) + 6.);
        let rows = uniform_list(
            "host-text-rows",
            page.rows(),
            cx.processor(move |view, range: std::ops::Range<usize>, _, _| {
                let Some(Shown {
                    state: State::Text { page, .. },
                    ..
                }) = &view.file
                else {
                    return Vec::new();
                };
                range
                    .filter_map(|at| Some((at, page.row(at)?.to_owned())))
                    .map(|(at, text)| {
                        div()
                            .id(("host-line", at))
                            .role(Role::ListItem)
                            .aria_label(text.clone())
                            .aria_position_in_set(at)
                            .h(height)
                            .px_2()
                            .whitespace_nowrap()
                            .child(text)
                    })
                    .collect()
            }),
        )
        .with_width_from_item(page.widest())
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(scroll)
        .flex_1()
        .min_h_0()
        .font(crate::fonts::Face::Editor.current(cx))
        .text_size(px(prefs.editor_size.into()))
        .line_height(height);
        let list = crate::speech::list(tr("Document"), page.rows(), rows);
        pane.children(remark.map(|text| {
            let line = div().px_2().text_color(rgb(ui.warning));
            line.child(crate::speech::news(text))
        }))
        .child(list)
        .children(crate::scrollbar::vertical(scroll, cx))
    }
}

impl Render for HostView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefs = cx.global::<crate::theme::Preferences>();
        let ui = prefs.colors().ui();
        let left_out: usize = self.lists.values().map(|list| list.left_out).sum();
        div()
            .id("host-files")
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(self.label(&HostPath::default()))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, w, cx| w.focus(&view.focus, cx)),
            )
            .bg(prefs.pane_background(ui.field))
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .text_color(rgb(ui.text))
            .child(self.bar(ui, cx))
            .children(self.notice.as_ref().map(|text| notice(ui, text)))
            .child(self.tree(ui, cx))
            .children((left_out > 0).then(|| {
                let text = msg("{} names are not shown.", &[&left_out]);
                notice(ui, &text)
            }))
            .children(self.file.as_ref().map(|file| self.preview(file, ui, cx)))
            .child(
                status_bar(ui, cx)
                    .justify_between()
                    .child(crate::speech::text(tr("Read only")))
                    .children(self.loading.as_ref().map(|_| tr("Loading…"))),
            )
    }
}
