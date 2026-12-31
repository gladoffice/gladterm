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
        host::{Files, HostFolder, HostPath, Listing, Root, Start},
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

const WINDOWS: &str = "Files on a Windows host are not supported yet.";

/// Where to look.
#[derive(Clone)]
enum Place {
    /// The project of a session, or else its folder.
    Session(String, u64),
    Folder(HostFolder),
}

/// Another place to go to, and what to select there.
struct Goal {
    place: Place,
    select: Option<HostPath>,
}

struct Line {
    path: HostPath,
    entry: Entry,
    depth: usize,
}

/// One folder of the host. The rows follow from the open folders and what the
/// host said about them.
struct Tree {
    root: Root,
    /// Also has those that nobody has listed yet.
    open: BTreeSet<HostPath>,
    lists: HashMap<HostPath, Listing>,
    lines: Vec<Line>,
}

impl Tree {
    fn new(root: Root) -> Self {
        Self {
            root,
            open: BTreeSet::from([HostPath::default()]),
            lists: HashMap::new(),
            lines: Vec::new(),
        }
    }

    fn missing(&self) -> Vec<HostPath> {
        let listed = |path: &&HostPath| !self.lists.contains_key(*path);
        self.open.iter().filter(listed).cloned().collect()
    }

    /// Take in what a load brought. A folder that was closed meanwhile stays
    /// closed. Returns what went wrong with one that is still open.
    fn accept(
        &mut self,
        lists: Vec<(HostPath, io::Result<Listing>)>,
    ) -> Option<(HostPath, io::Error)> {
        let mut failed = Vec::new();
        for (path, list) in lists {
            match list {
                Ok(list) if self.open.contains(&path) => _ = self.lists.insert(path, list),
                Ok(_) => {}
                Err(error) => failed.push((path, error)),
            }
        }
        self.arrange();
        // A folder that is gone has no row any more and needs no message.
        failed.retain(|(path, _)| self.open.contains(path));
        for (path, _) in &failed {
            // What was read before stays.
            if !self.lists.contains_key(path) {
                self.close(path);
            }
        }
        failed.into_iter().next()
    }

    /// Forget the folders that nobody has listed.
    fn settle(&mut self) {
        self.open.retain(|path| self.lists.contains_key(path));
        self.arrange();
    }

    fn close(&mut self, path: &HostPath) {
        self.open.retain(|other| !other.within(path));
        self.arrange();
    }

    fn arrange(&mut self) {
        let mut lines = Vec::new();
        let mut open = BTreeSet::new();
        self.walk(HostPath::default(), 0, &mut lines, &mut open);
        self.lists.retain(|path, _| open.contains(path));
        (self.lines, self.open) = (lines, open);
    }

    fn walk(
        &self,
        folder: HostPath,
        depth: usize,
        lines: &mut Vec<Line>,
        open: &mut BTreeSet<HostPath>,
    ) {
        if !self.open.contains(&folder) {
            return;
        }
        let list = self.lists.get(&folder);
        for entry in list.into_iter().flat_map(|list| &list.entries) {
            let path = folder.join(&entry.name);
            lines.push(Line {
                path: path.clone(),
                entry: entry.clone(),
                depth,
            });
            if entry.kind == Kind::Folder {
                self.walk(path, depth + 1, lines, open);
            }
        }
        open.insert(folder);
    }
}

/// The start of a file that arrived in full.
struct Shown {
    path: HostPath,
    size: u64,
    /// Missing if this is no text.
    text: Option<Text>,
}

struct Text {
    page: data::Plain,
    partial: bool,
    scroll: UniformListScrollHandle,
    /// The row of the keyboard.
    at: usize,
}

pub(crate) struct HostView {
    route: Route,
    host: Arc<str>,
    /// Whose project to show, by the instance of its service and its number.
    session: (String, u64),
    pub(crate) focus: FocusHandle,
    visible: bool,
    tree: Option<Tree>,
    selected: Option<HostPath>,
    scroll: UniformListScrollHandle,
    goal: Option<Goal>,
    /// List all open folders again, not only new ones.
    stale: bool,
    /// The user pressed F5. Only this connects again, and only this or a `goal`
    /// accepts another folder that has the path of the one on screen.
    anew: bool,
    /// Dropping it closes the connection, which ends the helper on the host.
    loading: Option<Task<()>>,
    /// The file that the user chose last. It can be another one than `file`
    /// until its text arrives.
    asked: Option<HostPath>,
    reading: Option<Task<()>>,
    file: Option<Shown>,
    /// Whether keys move in the text and not in the tree.
    in_text: bool,
    tree_error: Option<String>,
    file_error: Option<String>,
    /// The host could not be reached the last time.
    pub(crate) lost: bool,
}

type Loaded = (Root, Vec<(HostPath, io::Result<Listing>)>);

/// Whether the host itself refused, and the connection goes on.
fn refused(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Other
}

struct Load {
    route: Route,
    place: Place,
    known: Option<Root>,
    paths: Vec<HostPath>,
    /// Whether another folder at the same path is welcome.
    renew: bool,
    dial: bool,
}

impl Load {
    /// List folders. Only the first one if this turns out to be another root.
    async fn run(self) -> io::Result<Loaded> {
        if self.dial {
            // Only this knows why SSH fails.
            let failed = |e: io::Error| io::Error::new(io::ErrorKind::NotConnected, e.to_string());
            self.route.ensure().await.map_err(failed)?;
        }
        let (mut files, root) = match (self.place, &self.known) {
            (Place::Folder(_), Some(known)) if !self.renew => {
                (open(&self.route, known).await?, known.clone())
            }
            (Place::Folder(folder), _) => {
                let (files, root) = Files::open(self.route.path(), &folder).await?;
                // A link could have taken its place.
                if root.folder != folder {
                    return Err(gone(&folder));
                }
                (files, root)
            }
            (Place::Session(instance, id), _) => {
                let folder = project(&self.route, &instance, id).await?;
                Files::open(self.route.path(), &folder).await?
            }
        };
        let paths = if self.known.as_ref() == Some(&root) {
            self.paths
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
        Ok((root, lists))
    }
}

fn gone(folder: &HostFolder) -> io::Error {
    let folder = folder.text(&HostPath::default());
    io::Error::other(msg("The folder {} no longer exists.", &[&folder]))
}

/// Open the folder on screen, and never another one that has its path now.
async fn open(route: &Route, root: &Root) -> io::Result<Files> {
    let (files, found) = Files::open(route.path(), &root.folder).await?;
    if found == *root {
        Ok(files)
    } else {
        Err(gone(&root.folder))
    }
}

async fn project(route: &Route, instance: &str, id: u64) -> io::Result<HostFolder> {
    let list = SessionList::named(route.path()).await?;
    if list.instance != instance {
        return Err(io::Error::other(
            "Service changed. Reconnect this tab before opening a session.",
        ));
    }
    let entry = list.entries.iter().find(|entry| entry.id == id);
    let entry = entry.ok_or_else(|| io::Error::other("Session closed"))?;
    let folder = entry.project().ok_or_else(|| {
        io::Error::other(
            "The folder of this terminal is unknown. Change to another folder there and try again.",
        )
    })?;
    // Only Windows has paths without a slash in front.
    HostFolder::new(folder).ok_or_else(|| io::Error::other(WINDOWS))
}

async fn read(
    route: Route,
    root: Root,
    path: HostPath,
) -> io::Result<(Start, Option<data::Plain>)> {
    let mut files = open(&route, &root).await?;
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
    /// It loads nothing before it is visible.
    pub(crate) fn new(route: Route, host: Arc<str>, cx: &mut Context<Self>) -> Self {
        Self {
            route,
            host,
            session: Default::default(),
            focus: cx.focus_handle(),
            visible: false,
            tree: None,
            selected: None,
            scroll: Default::default(),
            goal: None,
            stale: false,
            anew: false,
            loading: None,
            asked: None,
            reading: None,
            file: None,
            in_text: false,
            tree_error: None,
            file_error: None,
            lost: false,
        }
    }

    pub(crate) fn route(&self) -> &Route {
        &self.route
    }

    /// Show the project of a session. What is open stays if it is the same one.
    pub(crate) fn show_session(
        &mut self,
        route: Route,
        instance: String,
        id: u64,
        cx: &mut Context<Self>,
    ) {
        // A view from another window can have a tunnel that is gone.
        self.route = route;
        self.session = (instance, id);
        self.go_to_session();
        self.sync(cx);
    }

    fn go_to_session(&mut self) {
        let (instance, id) = self.session.clone();
        self.goal = Some(Goal {
            place: Place::Session(instance, id),
            select: None,
        });
    }

    /// A hidden view does nothing. It looks again once it is back, but only at the
    /// same folder and without connecting again.
    pub(crate) fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            self.look_again();
        } else {
            self.anew = false;
            self.reading = None;
        }
        self.sync(cx);
    }

    /// All that is on screen comes from the host again.
    fn look_again(&mut self) {
        match &mut self.tree {
            Some(tree) => {
                tree.open.insert(HostPath::default());
                self.stale = true;
            }
            None if self.goal.is_none() => self.go_to_session(),
            None => {}
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.look_again();
        self.anew = true;
        self.sync(cx);
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        let folder = self.tree.as_ref().map(|tree| &tree.root.folder);
        if let Some((above, name)) = folder.and_then(HostFolder::up) {
            self.goal = Some(Goal {
                place: Place::Folder(above),
                select: Some(name),
            });
            self.sync(cx);
        }
    }

    /// Load what is missing now, instead of what still loads.
    fn sync(&mut self, cx: &mut Context<Self>) {
        self.loading = None;
        cx.notify();
        if !self.visible {
            return;
        }
        let tree = self.tree.as_ref();
        let known = tree.map(|tree| tree.root.clone());
        let paths = match tree {
            Some(tree) if self.goal.is_some() || self.stale => tree.open.iter().cloned().collect(),
            Some(tree) => tree.missing(),
            None => vec![],
        };
        let place = match (&self.goal, &known) {
            (Some(goal), _) => goal.place.clone(),
            (None, Some(root)) if !paths.is_empty() => Place::Folder(root.folder.clone()),
            _ => return,
        };
        let load = Load {
            route: self.route.clone(),
            place,
            known,
            paths,
            renew: self.goal.is_some() || self.anew,
            dial: self.anew,
        };
        let work = cx.background_spawn(load.run());
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |view, cx| view.loaded(result, cx));
        }));
    }

    fn loaded(&mut self, result: io::Result<Loaded>, cx: &mut Context<Self>) {
        self.loading = None;
        self.anew = false;
        let goal = self.goal.take();
        let again = std::mem::take(&mut self.stale) || goal.is_some();
        self.reached(result.as_ref().err());
        self.tree_error = None;
        cx.notify();
        let (root, lists) = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                self.tree_error = Some(self.explain(&error));
                if let Some(tree) = &mut self.tree {
                    tree.settle();
                }
                return;
            }
        };
        let tree = match self.tree.take() {
            Some(tree) if tree.root == root => tree,
            _ => {
                self.selected = None;
                self.scroll = Default::default();
                self.close_file();
                Tree::new(root)
            }
        };
        let tree = self.tree.insert(tree);
        if let Some((path, error)) = tree.accept(lists) {
            let (label, error) = (self.label(&path), self.explain(&error));
            self.tree_error = Some(msg("Cannot list {}. {}", &[&label, &error]));
        }
        if let Some(select) = goal.and_then(|goal| goal.select) {
            self.selected = Some(select);
            self.reveal();
        }
        if again && let Some(path) = self.asked.clone() {
            self.read(path, cx);
        }
        // Folders that were opened meanwhile.
        if self.tree.as_ref().is_some_and(|t| !t.missing().is_empty()) {
            self.sync(cx);
        }
    }

    /// Note whether the last attempt got to the host.
    fn reached(&mut self, error: Option<&io::Error>) {
        let silent = |e: &io::Error| e.kind() == io::ErrorKind::TimedOut;
        let lost = error.is_some_and(|e| !refused(e) && !silent(e));
        if self.lost && !lost {
            self.tree_error = None;
            self.file_error = None;
        }
        self.lost = lost;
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

    fn lines(&self) -> &[Line] {
        self.tree.as_ref().map_or(&[], |tree| &tree.lines)
    }

    fn label(&self, path: &HostPath) -> String {
        let tree = self.tree.as_ref();
        let path = tree.map(|tree| plain(&tree.root.folder.text(path)));
        format!("{}:{}", self.host, path.unwrap_or_default())
    }

    fn position(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.lines().iter().position(|line| line.path == *selected)
    }

    fn reveal(&self) {
        if let Some(at) = self.position() {
            self.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    fn select(&mut self, at: usize, cx: &mut Context<Self>) {
        self.selected = self.lines().get(at).map(|line| line.path.clone());
        self.reveal();
        cx.notify();
    }

    fn is_open(&self, path: &HostPath) -> bool {
        self.tree.as_ref().is_some_and(|t| t.open.contains(path))
    }

    fn fold(&mut self, path: HostPath, open: bool, cx: &mut Context<Self>) {
        let Some(tree) = &mut self.tree else {
            return;
        };
        cx.notify();
        if open {
            tree.open.insert(path);
            // The end of a load asks for this one.
            if self.loading.is_none() {
                self.sync(cx);
            }
        } else {
            let waits = !tree.lists.contains_key(&path);
            tree.close(&path);
            if waits {
                self.sync(cx);
            }
        }
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        self.select(at, cx);
        let Some(Line { path, entry, .. }) = self.lines().get(at) else {
            return;
        };
        let (path, kind) = (path.clone(), entry.kind);
        match kind {
            Kind::Folder => self.fold(path.clone(), !self.is_open(&path), cx),
            // The host says why it does not open a link or a pipe.
            _ => self.read(path, cx),
        }
    }

    /// What is on screen stays until the new text is here.
    fn read(&mut self, path: HostPath, cx: &mut Context<Self>) {
        let Some(tree) = &self.tree else {
            return;
        };
        let work = read(self.route.clone(), tree.root.clone(), path.clone());
        let work = cx.background_spawn(work);
        self.asked = Some(path.clone());
        self.file_error = None;
        self.reading = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |view, cx| view.finish(path, result, cx));
        }));
        cx.notify();
    }

    fn finish(
        &mut self,
        path: HostPath,
        result: io::Result<(Start, Option<data::Plain>)>,
        cx: &mut Context<Self>,
    ) {
        self.reading = None;
        self.reached(result.as_ref().err());
        cx.notify();
        let (start, page) = match result {
            Ok(done) => done,
            Err(error) => {
                let text = self.explain(&error);
                self.file_error = Some(if refused(&error) {
                    msg("Cannot preview {}. {}", &[&self.label(&path), &text])
                } else {
                    text
                });
                return;
            }
        };
        // The same file stays where it was.
        let old = self.file.take().filter(|file| file.path == path);
        self.in_text &= old.is_some();
        let old = old.and_then(|file| file.text);
        let (scroll, at) = old.map_or_else(Default::default, |text| (text.scroll, text.at));
        self.file = Some(Shown {
            path,
            size: start.size,
            text: page.map(|page| Text {
                partial: start.partial || page.clipped,
                at: at.min(page.rows().saturating_sub(1)),
                scroll,
                page,
            }),
        });
    }

    fn close_file(&mut self) {
        self.asked = None;
        self.reading = None;
        self.file = None;
        self.file_error = None;
        self.in_text = false;
    }

    /// Text that has at least one row.
    fn text(&self) -> Option<&Text> {
        let text = self.file.as_ref()?.text.as_ref()?;
        (text.page.rows() > 0).then_some(text)
    }

    fn copy_path(&self, cx: &mut Context<Self>) {
        let path = self.selected.clone().unwrap_or_default();
        if let Some(tree) = &self.tree {
            let text = tree.root.folder.text(&path);
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn copy_text(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.page.text.clone()));
        }
    }

    /// Stop what loads, or else leave the text, or else close it.
    fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.loading.is_some() || self.reading.is_some() {
            self.loading = None;
            self.reading = None;
            self.goal = None;
            self.stale = false;
            self.anew = false;
            self.asked = self.file.as_ref().map(|file| file.path.clone());
            if let Some(tree) = &mut self.tree {
                tree.settle();
            }
        } else if self.in_text {
            self.in_text = false;
        } else if self.file.is_some() || self.file_error.is_some() {
            self.close_file();
        } else {
            return false;
        }
        cx.notify();
        true
    }

    /// Escape goes on to the window if there is nothing to stop or close.
    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let in_text = self.in_text && self.text().is_some();
        let used = if mods == Modifiers::secondary_key(cx) && key == "c" {
            if in_text {
                self.copy_text(cx);
            } else {
                self.copy_path(cx);
            }
            true
        } else if key == "tab" && (mods == Modifiers::default() || mods == Modifiers::shift()) {
            self.in_text = !in_text && self.text().is_some();
            cx.notify();
            in_text || self.in_text
        } else if mods != Modifiers::default() {
            false
        } else {
            match key {
                "escape" => self.escape(cx),
                "f5" if !e.is_held => {
                    self.refresh(cx);
                    true
                }
                _ if in_text => self.text_key(key, cx),
                _ => self.tree_key(key, e.is_held, cx),
            }
        };
        if used {
            cx.stop_propagation();
        }
    }

    fn text_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.file.as_mut().and_then(|file| file.text.as_mut()) else {
            return false;
        };
        let rows = text.page.rows();
        let page = || explorer::page_lines(&text.scroll, rows);
        let at = match key {
            "up" => text.at.saturating_sub(1),
            "down" => text.at + 1,
            "pageup" => text.at.saturating_sub(page()),
            "pagedown" => text.at + page(),
            "home" => 0,
            "end" => rows,
            "left" | "right" => {
                let handle = text.scroll.0.borrow().base_handle.clone();
                let step = px(if key == "left" { 80. } else { -80. });
                let mut to = handle.offset();
                to.x = (to.x + step).clamp(-handle.max_offset().x, px(0.));
                handle.set_offset(to);
                cx.notify();
                return true;
            }
            _ => return false,
        };
        text.at = at.min(rows.saturating_sub(1));
        text.scroll.scroll_to_item(text.at, ScrollStrategy::Nearest);
        cx.notify();
        true
    }

    fn tree_key(&mut self, key: &str, held: bool, cx: &mut Context<Self>) -> bool {
        let lines = self.lines();
        let last = lines.len().saturating_sub(1);
        let page = || explorer::page_lines(&self.scroll, lines.len());
        let at = self.position();
        let line = at.map(|at| &lines[at]);
        let to = match (key, at) {
            ("down", at) => at.map_or(0, |at| at + 1),
            ("up", at) => at.map_or(0, |at| at.saturating_sub(1)),
            ("pagedown", at) => at.map_or(0, |at| at + page()),
            ("pageup", at) => at.map_or(0, |at| at.saturating_sub(page())),
            ("home", _) => 0,
            ("end", _) => last,
            ("backspace", _) if !held => {
                self.up(cx);
                return true;
            }
            ("enter", Some(at)) if !held => {
                self.choose(at, cx);
                return true;
            }
            ("left" | "right", Some(at)) => {
                let line = line.unwrap();
                let (path, open) = (line.path.clone(), self.is_open(&line.path));
                if key == "left" && !open {
                    let above = |other: &Line| other.depth < line.depth;
                    lines[..at].iter().rposition(above).unwrap_or(at)
                } else {
                    if key == "left" || line.entry.kind == Kind::Folder && !open {
                        self.fold(path, key == "right", cx);
                    }
                    return true;
                }
            }
            _ => return false,
        };
        self.select(to.min(last), cx);
        true
    }

    fn row(&self, at: usize, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let line = &self.lines()[at];
        let folder = line.entry.kind == Kind::Folder;
        let open = self.is_open(&line.path);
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
            .when(selected && !self.in_text, |row| {
                row.aria_active_descendant()
            })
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
                let at = view.lines().iter().position(|line| line.path == path);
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
        let folder = self.tree.as_ref().map(|tree| &tree.root.folder);
        let above = folder.is_some_and(|folder| folder.up().is_some());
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
        let pane = div().flex_1().min_h_0().flex().flex_col().on_mouse_down(
            MouseButton::Left,
            cx.listener(|view, _, _, cx| {
                view.in_text = false;
                cx.notify();
            }),
        );
        let count = self.lines().len();
        if count == 0 {
            let tree = self.tree.as_ref();
            let empty = tree.is_some_and(|tree| tree.lists.contains_key(&HostPath::default()));
            return pane.children(empty.then(|| note(ui, tr("This folder is empty."))));
        }
        let rows = uniform_list(
            "host-tree",
            count,
            cx.processor(move |view, range: std::ops::Range<usize>, _, cx| {
                let rows = range.filter(|at| *at < view.lines().len());
                rows.map(|at| view.row(at, ui, cx)).collect()
            }),
        );
        pane.child(
            div()
                .id("host-entries")
                .role(Role::Tree)
                .aria_label(tr("Files"))
                .aria_size_of_set(count)
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(rows.track_scroll(&self.scroll).flex_1().min_h_0()),
        )
        .children(crate::scrollbar::vertical(&self.scroll, cx))
    }

    fn preview(&self, file: &Shown, ui: UiColors, cx: &Context<Self>) -> Div {
        let size = crate::speech::text(data::byte_size(file.size));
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
            .child(div().flex_none().text_color(rgb(ui.muted)).child(size));
        if self.text().is_some() {
            let copy = crate::icon!("copy", 15.);
            let hint = tr("Copy").into();
            bar = bar.child(Self::tool("host-text", copy, hint, ui, cx, |view, cx| {
                view.copy_text(cx);
            }));
        }
        let hint = tr("Close").into();
        let bar = bar.child(Self::tool("host-close", close, hint, ui, cx, |view, cx| {
            view.close_file();
            cx.notify();
        }));
        let pane = pane.child(bar);
        let Some(text) = &file.text else {
            return pane.child(notice(ui, tr("No preview for files on a host yet.")));
        };
        let (page, scroll) = (&text.page, &text.scroll);
        if page.rows() == 0 {
            return pane.child(note(ui, tr("This file is empty.")));
        }
        let prefs = cx.global::<crate::theme::Preferences>();
        let height = px(f32::from(prefs.editor_size) + 6.);
        let rows = uniform_list(
            "host-text-rows",
            page.rows(),
            cx.processor(move |view, range: std::ops::Range<usize>, _, cx| {
                let Some(text) = view.text() else {
                    return Vec::new();
                };
                let current = view.in_text.then_some(text.at);
                range
                    .filter_map(|at| Some((at, text.page.row(at)?.to_owned())))
                    .map(|(at, text)| {
                        div()
                            .id(("host-line", at))
                            .role(Role::ListItem)
                            .aria_label(text.clone())
                            .aria_position_in_set(at)
                            .h(height)
                            .px_2()
                            .whitespace_nowrap()
                            .when(current == Some(at), |row| {
                                row.bg(rgb(ui.selected))
                                    .aria_active_descendant()
                                    .child(explorer::selection_bar(ui))
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |view, _, _, cx| {
                                    let file = view.file.as_mut();
                                    if let Some(text) = file.and_then(|f| f.text.as_mut()) {
                                        text.at = at;
                                        view.in_text = true;
                                        cx.notify();
                                    }
                                }),
                            )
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
        pane.children(text.partial.then(|| {
            let line = div().px_2().text_color(rgb(ui.warning));
            line.child(crate::speech::news(tr("Partial")))
        }))
        .child(list)
        .children(crate::scrollbar::vertical(scroll, cx))
    }
}

impl Render for HostView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefs = cx.global::<crate::theme::Preferences>();
        let ui = prefs.colors().ui();
        let lists = self.tree.iter().flat_map(|tree| tree.lists.values());
        let left_out = lists.fold(false, |some, list| some | list.left_out);
        let mut errors = vec![&self.tree_error, &self.file_error];
        // Without a connection both say the same.
        errors.dedup();
        let errors = errors.into_iter().flatten().map(|text| notice(ui, text));
        let busy = self.loading.is_some() || self.reading.is_some();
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
            .children(errors)
            .child(self.tree(ui, cx))
            .children(left_out.then(|| notice(ui, tr("Some names are not shown."))))
            .children(self.file.as_ref().map(|file| self.preview(file, ui, cx)))
            .child(
                status_bar(ui, cx)
                    .justify_between()
                    .child(crate::speech::text(tr("Read only")))
                    .children(busy.then(|| tr("Loading…"))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> HostPath {
        let names = text.split('/').filter(|name| !name.is_empty());
        names.fold(HostPath::default(), |path, name| path.join(name))
    }

    /// Names with a slash at the end are folders.
    fn list(folder: &str, names: &[&str]) -> (HostPath, io::Result<Listing>) {
        let entries = names.iter().map(|name| Entry {
            name: name.trim_end_matches('/').into(),
            kind: if name.ends_with('/') {
                Kind::Folder
            } else {
                Kind::File
            },
        });
        let list = Listing {
            entries: entries.collect(),
            left_out: false,
        };
        (path(folder), Ok(list))
    }

    fn tree() -> Tree {
        let mut tree = Tree::new(Root::example());
        assert!(tree.accept(vec![list("", &["a/", "b/", "c"])]).is_none());
        tree
    }

    fn shown(tree: &Tree) -> Vec<String> {
        let folder = &tree.root.folder;
        let lines = tree.lines.iter();
        lines.map(|line| folder.text(&line.path)).collect()
    }

    #[test]
    fn a_folder_that_was_closed_during_a_load_stays_closed() {
        let mut tree = tree();
        tree.open.insert(path("a"));
        assert_eq!(tree.missing(), [path("a")]);
        tree.accept(vec![list("a", &["x/", "y"])]);
        tree.open.insert(path("a/x"));
        tree.accept(vec![list("a/x", &["deep"])]);
        assert_eq!(
            shown(&tree),
            ["/s/a", "/s/a/x", "/s/a/x/deep", "/s/a/y", "/s/b", "/s/c"]
        );
        // A refresh has all three, and one of them closes before it ends.
        let refresh = || {
            vec![
                list("", &["a/", "b/", "c"]),
                list("a", &["x/", "y"]),
                list("a/x", &["deep"]),
            ]
        };
        tree.close(&path("a"));
        assert!(tree.accept(refresh()).is_none());
        assert_eq!(shown(&tree), ["/s/a", "/s/b", "/s/c"]);
        assert_eq!((tree.open.len(), tree.lists.len()), (1, 1));
        // It opens with nothing inside open.
        tree.open.insert(path("a"));
        tree.accept(refresh());
        assert_eq!(shown(&tree), ["/s/a", "/s/a/x", "/s/a/y", "/s/b", "/s/c"]);
    }

    #[test]
    fn an_error_keeps_what_was_read_and_a_folder_that_is_gone_has_none() {
        let mut tree = tree();
        let error = |folder: &str| (path(folder), Err(io::Error::other("no")));
        tree.open.extend([path("a"), path("b")]);
        let failed = tree.accept(vec![list("a", &["x"]), error("b")]).unwrap();
        assert_eq!(failed.0, path("b"));
        assert!(tree.missing().is_empty() && !tree.open.contains(&path("b")));
        // The next time only this one fails.
        let all = vec![list("", &["a/", "b/", "c"]), error("a")];
        assert_eq!(tree.accept(all).unwrap().0, path("a"));
        assert_eq!(shown(&tree), ["/s/a", "/s/a/x", "/s/b", "/s/c"]);
        // Now it is gone.
        assert!(tree.accept(vec![list("", &["b/"]), error("a")]).is_none());
        assert_eq!(shown(&tree), ["/s/b"]);
        assert_eq!(tree.open.len(), 1);
    }

    #[test]
    fn a_canceled_load_leaves_no_open_folder_behind() {
        let mut tree = tree();
        tree.open.insert(path("a"));
        tree.settle();
        assert!(tree.missing().is_empty() && !tree.open.contains(&path("a")));
        assert_eq!(shown(&tree).len(), 3);
        // The first folder cannot be listed. Nothing asks again by itself.
        let mut tree = Tree::new(Root::example());
        let error = io::Error::other("no");
        assert!(tree.accept(vec![(path(""), Err(error))]).is_some());
        assert!(tree.missing().is_empty() && tree.lines.is_empty());
    }
}
