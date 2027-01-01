//! Files on the host of an SSH session: a tree, one file to read or edit, and the
//! changes in Git.
//! This is not one of the [`Views`](super::Views). They work on local paths, and
//! one forgotten check would change a local file under the name of a remote one.
//! Each action has its own connection, so nothing runs on the host in between.
mod git;
mod preview;
mod save;
mod search;

use super::{
    browser::tool, chevron, edit::encoding::Encodings, explorer, icons, image::Viewport, note,
    notice, status_bar, tip,
};
use crate::{
    button::button,
    i18n::{msg, tr},
    tabs::{Route, path_end},
    theme::{Color, UiColors},
    wire::{
        self, SessionList,
        host::{Files, HostFolder, HostPath, LONGEST, Listing, Root},
    },
};
use futures_channel::mpsc;
use futures_util::StreamExt;
use git::{Git, Mode};
use gladterm_control::files::{Entry, Kind};
use gpui::{
    ClipboardItem, Context, Div, FocusHandle, KeyDownEvent, Modifiers, MouseButton, Role,
    ScrollStrategy, Stateful, Task, UniformListScrollHandle, Window, div, prelude::*, px, rgb,
    uniform_list,
};
use preview::{Find, Shown, Step};
pub(crate) use save::Stamp;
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
    /// The folder of a file that this session names, and the file itself.
    File(String, u64, Location),
}

/// A place in a file as a program in a terminal writes it.
#[derive(Clone)]
pub(crate) struct Location {
    pub name: String,
    pub line: usize,
    /// In bytes.
    pub column: usize,
}

/// Another place to go to, and what to select there.
struct Goal {
    place: Place,
    select: Option<HostPath>,
    /// The unsaved text that may go for it.
    given_up: Option<Stamp>,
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
    /// How much of a long text is here.
    percent: Option<u64>,
    file: Option<Shown>,
    text_focus: FocusHandle,
    /// Where a picture is and how large.
    viewport: Viewport,
    find: Option<Find>,
    search: Option<search::Search>,
    /// A search that made room for another list.
    kept: Option<search::Search>,
    /// Where to go in the file that was asked for.
    jump: Option<search::Jump>,
    /// The Find field that went away with its file.
    old_field: Option<FocusHandle>,
    /// The open list of encodings.
    encodings: Option<Encodings>,
    git: Git,
    tree_error: Option<String>,
    file_error: Option<String>,
    /// The host could not be reached the last time.
    pub(crate) lost: bool,
}

struct Loaded {
    root: Root,
    lists: Vec<(HostPath, io::Result<Listing>)>,
    /// What [`Place::File`] has found.
    file: Option<HostPath>,
}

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
        let mut file = None;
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
            (Place::File(instance, id, place), known) => {
                let (files, root, path) =
                    find(&self.route, known.as_ref(), &instance, id, &place.name).await?;
                file = Some(path);
                (files, root)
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
        Ok(Loaded { root, lists, file })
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

async fn session(route: &Route, instance: &str, id: u64) -> io::Result<wire::Entry> {
    let list = SessionList::named(route.path()).await?;
    if list.instance != instance {
        return Err(io::Error::other(
            "Service changed. Reconnect this tab before opening a session.",
        ));
    }
    let entry = list.entries.into_iter().find(|entry| entry.id == id);
    entry.ok_or_else(|| io::Error::other("Session closed"))
}

fn unknown() -> io::Error {
    io::Error::other(
        "The folder of this terminal is unknown. Change to another folder there and try again.",
    )
}

/// Only Windows has paths without a slash in front.
fn folder(path: &str) -> io::Result<HostFolder> {
    HostFolder::new(path).ok_or_else(|| io::Error::other(WINDOWS))
}

async fn project(route: &Route, instance: &str, id: u64) -> io::Result<HostFolder> {
    let entry = session(route, instance, id).await?;
    folder(entry.project().ok_or_else(unknown)?)
}

/// Open the folder on screen, the project or else the folder of a file, whichever
/// has the file first. Output chose the name, so no link in it is followed.
async fn find(
    route: &Route,
    known: Option<&Root>,
    instance: &str,
    id: u64,
    name: &str,
) -> io::Result<(Files, Root, HostPath)> {
    let entry = session(route, instance, id).await?;
    let here = entry.current.as_deref().map(folder).transpose()?;
    let file = HostFolder::named(here.as_ref(), name).ok_or_else(unknown)?;
    let project = entry.project().map(|path| folder(path)).transpose()?;
    if let Some(known) = known
        && let Some(path) = known.folder.place_of(&file)
    {
        let (files, found) = Files::open(route.path(), &known.folder).await?;
        return if found.folder == known.folder {
            Ok((files, found, path))
        } else {
            Err(gone(&known.folder))
        };
    }
    let inside = project.and_then(|root| root.place_of(&file).map(|path| (root, path)));
    let (folder, path) = inside.or_else(|| file.up()).ok_or_else(unknown)?;
    let elsewhere = async {
        let (mut files, root) = Files::open(route.path(), &folder).await?;
        if root.folder != folder {
            return Err(io::Error::other("Links are not followed here."));
        }
        // The view stays where it is if there is nothing to show.
        files.read(&path, 0, false, |_| true, |_| ()).await?;
        Ok((files, root, path))
    };
    elsewhere.await.map_err(|error| {
        if !refused(&error) {
            return error;
        }
        let name = plain_path(&file.text(&HostPath::default()));
        let why = tr(&plain(&error.to_string())).to_owned();
        io::Error::other(msg("Cannot preview {}. {}", &[&name, &why]))
    })
}

/// Never let a text of the host hide or reorder what stands beside it, or take
/// long to lay out.
fn plain(text: &str) -> String {
    let text: String = text.chars().take(LONGEST).collect();
    super::mark_directions(&text.replace(char::is_control, "�")).into_owned()
}

/// The same for a path. Its end matters most.
fn plain_path(path: &str) -> String {
    let start = path.char_indices().rev().nth(LONGEST - 1);
    plain(&path[start.map_or(0, |(at, _)| at)..])
}

impl HostView {
    /// It loads nothing before it is visible.
    pub(crate) fn new(route: Route, host: Arc<str>, cx: &mut Context<Self>) -> Self {
        cx.on_release(|view, cx| view.close_file(cx)).detach();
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
            percent: None,
            file: None,
            text_focus: cx.focus_handle(),
            viewport: Viewport::default(),
            find: None,
            search: None,
            kept: None,
            jump: None,
            old_field: None,
            encodings: None,
            git: Git::default(),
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

    /// Go to a place in a file that the terminal of a session names.
    pub(crate) fn show_location(
        &mut self,
        route: Route,
        instance: String,
        id: u64,
        location: Location,
        cx: &mut Context<Self>,
    ) {
        self.route = route;
        self.session = (instance.clone(), id);
        self.goal = Some(Goal {
            place: Place::File(instance, id, location),
            select: None,
            given_up: None,
        });
        self.sync(cx);
    }

    fn go_to_session(&mut self) {
        let (instance, id) = self.session.clone();
        self.goal = Some(Goal {
            place: Place::Session(instance, id),
            select: None,
            given_up: None,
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
            self.git.loading = None;
            self.forget_location();
            self.stop_search();
        }
        self.sync(cx);
    }

    /// A later click or look goes elsewhere. The path would also mean another file
    /// once the terminal is in another folder.
    fn forget_location(&mut self) {
        let waits = |goal: &Goal| matches!(goal.place, Place::File(..));
        if self.goal.as_ref().is_some_and(waits) {
            self.goal = None;
            self.loading = None;
        }
    }

    fn drop_location(&mut self, cx: &mut Context<Self>) {
        let waited = self.loading.is_some();
        self.forget_location();
        if waited && self.loading.is_none() {
            self.sync(cx);
        }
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
        self.forget_location();
        self.look_again();
        self.anew = true;
        let protected = self.protected(cx);
        if let Some(file) = &mut self.file
            && !protected
        {
            file.chosen = None;
        }
        self.sync(cx);
    }

    fn up(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.leave(w, cx, |view, given_up, cx| {
            let folder = view.tree.as_ref().map(|tree| &tree.root.folder);
            if let Some((above, name)) = folder.and_then(HostFolder::up) {
                view.goal = Some(Goal {
                    place: Place::Folder(above),
                    select: Some(name),
                    given_up,
                });
                view.sync(cx);
            }
        });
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
        let stale = std::mem::take(&mut self.stale);
        let again = stale || goal.is_some();
        self.reached(result.as_ref().err());
        self.tree_error = None;
        cx.notify();
        let Loaded { root, lists, file } = match result {
            Ok(loaded) => loaded,
            Err(error) => {
                self.tree_error = Some(self.explain(&error));
                if let Some(tree) = &mut self.tree {
                    tree.settle();
                }
                return;
            }
        };
        let given_up = goal.as_ref().and_then(|goal| goal.given_up.as_ref());
        let keeps = self.keeps(given_up, cx);
        if let Some(tree) = self.tree.as_mut().filter(|tree| keeps && tree.root != root) {
            self.tree_error = Some(save::first());
            tree.settle();
            return;
        }
        let placed = self.position().is_some();
        let tree = match self.tree.take() {
            Some(tree) if tree.root == root => tree,
            _ => {
                self.selected = None;
                self.scroll = Default::default();
                self.close_file(cx);
                self.git.forget();
                // Its rows name files of the other folder.
                self.close_search(cx);
                Tree::new(root)
            }
        };
        let tree = self.tree.insert(tree);
        if let Some(file) = &file {
            tree.open.extend(file.above());
        }
        if let Some((path, error)) = tree.accept(lists) {
            let (label, error) = (self.label(&path), self.explain(&error));
            self.tree_error = Some(msg("Cannot list {}. {}", &[&label, &error]));
        }
        let (place, select) = goal.map_or((None, None), |goal| (Some(goal.place), goal.select));
        if let Some(select) = select.or_else(|| file.clone()) {
            self.selected = Some(select);
            self.reveal();
        } else if !placed {
            // The folder of a selected file has just arrived.
            self.reveal();
        }
        if again {
            self.list_git(cx);
        }
        if let (Some(path), Some(Place::File(_, _, place))) = (file, place) {
            let jump = search::Jump {
                path,
                line: place.line,
                column: place.column,
                text: None,
            };
            if self.saving() && self.shows(&jump.path) {
                self.move_to(jump, cx);
            } else {
                self.read_at(jump, None, cx);
            }
        } else if again {
            self.preview_again(cx);
        }
        if stale {
            self.search_again(cx);
        }
        // Folders that were opened meanwhile.
        if self.tree.as_ref().is_some_and(|t| !t.missing().is_empty()) {
            self.sync(cx);
        }
    }

    /// Note whether the last attempt got to the host. Without a connection all that
    /// is on screen can be old, and each part says so until it has loaded again.
    fn reached(&mut self, error: Option<&io::Error>) {
        let silent = |e: &io::Error| e.kind() == io::ErrorKind::TimedOut;
        let lost = error.is_some_and(|e| !refused(e) && !silent(e));
        self.lost = lost;
        let Some(text) = error.filter(|_| lost).map(|error| self.explain(error)) else {
            return;
        };
        if self.tree.is_some() {
            self.tree_error = Some(text.clone());
        }
        if self.git.has_list() {
            self.git.error = Some(text.clone());
        }
        if self.file.is_some() || self.git.patch.is_some() {
            self.file_error = Some(text);
        }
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
        // A new service can also find an old helper.
        if text.starts_with("unknown variant `") {
            return self.too_old();
        }
        tr(&plain(&text)).to_owned()
    }

    fn too_old(&self) -> String {
        msg(
            "GladTerm on {} is too old for this. Update it there and restart its service when your terminals allow it.",
            &[&self.host],
        )
    }

    fn lines(&self) -> &[Line] {
        self.tree.as_ref().map_or(&[], |tree| &tree.lines)
    }

    fn label(&self, path: &HostPath) -> String {
        let tree = self.tree.as_ref();
        let path = tree.map(|tree| plain_path(&tree.root.folder.text(path)));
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

    fn choose(&mut self, at: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.select(at, cx);
        self.drop_location(cx);
        let Some(Line { path, entry, .. }) = self.lines().get(at) else {
            return;
        };
        let (path, kind) = (path.clone(), entry.kind);
        match kind {
            Kind::Folder => self.fold(path.clone(), !self.is_open(&path), cx),
            Kind::File => self.leave_for(path, None, w, cx),
            // The host says why it does not open a link or a pipe.
            _ => self.read_text(path, None, cx),
        }
    }

    /// What is on screen stays until the new text is here. Unsaved text stays
    /// even then, unless it is what the user has `given_up`.
    fn read(&mut self, path: HostPath, given_up: Option<Stamp>, cx: &mut Context<Self>) {
        let Some(tree) = &self.tree else {
            return;
        };
        // The end of a save says what the file is.
        if self.saving() {
            return;
        }
        let (send, mut steps) = mpsc::unbounded();
        let (route, root) = (self.route.clone(), tree.root.clone());
        // Unsaved text is only compared with the file.
        let here = self.file.as_ref().is_some_and(|file| file.path == path);
        let check = here && given_up.is_none() && self.protected(cx);
        // While a save could still come, the old text must not look like its result.
        let settled = check || here && self.unknown();
        let chosen = self.chosen(&path);
        let work = preview::fetch(route, root, path.clone(), check, settled, chosen, send);
        let work = cx.background_spawn(work);
        self.asked = Some(path.clone());
        // Changes still has a say about a file that it has opened.
        let other = |asked: &mut git::Subject| *asked != git::Subject::File(path.clone());
        self.git.asked.take_if(other);
        self.percent = None;
        self.jump = None;
        self.reading = Some(cx.spawn(async move |this, cx| {
            // Dropping it closes the connection.
            let _work = work;
            while let Some(mut step) = steps.next().await {
                // The user can choose another encoding while the bytes are on their
                // way, and also while they are decoded.
                while let Ok(chosen) = this.update(cx, |view, _| view.chosen(&path))
                    && !step.follows(chosen)
                {
                    step = cx
                        .background_spawn(async move { step.follow(chosen) })
                        .await;
                }
                let _ = this.update(cx, |view, cx| view.step(&path, step, given_up.as_ref(), cx));
            }
        }));
        cx.notify();
    }

    fn step(
        &mut self,
        path: &HostPath,
        step: Step,
        given_up: Option<&Stamp>,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let here = self.file.as_ref().is_some_and(|file| file.path == *path);
        let done = match step {
            Step::Percent(percent) => {
                self.percent = Some(percent);
                return;
            }
            // Do not shrink a text that is here in full.
            Step::Start(got) if here => {
                let file = self.file.as_ref();
                if file.is_some_and(|file| file.begins_with(&got)) {
                    self.follow_jump(false, cx);
                }
                return;
            }
            Step::Start(got) if !self.keeps(given_up, cx) => {
                self.show(path.clone(), got, cx);
                return self.follow_jump(false, cx);
            }
            Step::Start(got) => Ok(got),
            Step::Done(done) => done,
        };
        self.reading = None;
        self.reached(done.as_ref().err());
        match done {
            Ok(got) if self.keeps(given_up, cx) => {
                self.file_error = None;
                if here {
                    self.compare(got);
                    self.follow_jump(true, cx);
                } else {
                    // The user has typed while the other file was loading.
                    self.ask_for_shown();
                    self.jump = None;
                    self.file_error = Some(save::first());
                }
            }
            Ok(got) => {
                self.file_error = None;
                if self.protected(cx) || !self.has(path, &got) {
                    self.show(path.clone(), got, cx);
                }
                self.follow_jump(true, cx);
            }
            Err(error) => {
                let text = self.explain(&error);
                self.file_error = Some(if refused(&error) {
                    msg("Cannot preview {}. {}", &[&self.label(path), &text])
                } else {
                    text
                });
            }
        }
    }

    /// Forget what was asked for and did not come.
    fn ask_for_shown(&mut self) {
        self.asked = self.file.as_ref().map(|file| file.path.clone());
        let file = self.asked.clone().map(git::Subject::File);
        self.git.asked = match &self.git.patch {
            Some(patch) => Some(patch.subject.clone()),
            None => self
                .git
                .asked
                .take()
                .filter(|asked| file.as_ref() == Some(asked)),
        };
    }

    fn shows(&self, path: &HostPath) -> bool {
        self.file.as_ref().is_some_and(|file| file.path == *path)
    }

    /// Read a file that was not chosen in Changes, so Git has no say about it.
    fn read_text(&mut self, path: HostPath, given_up: Option<Stamp>, cx: &mut Context<Self>) {
        self.git.asked = None;
        self.read(path, given_up, cx);
    }

    fn close_file(&mut self, cx: &mut gpui::App) {
        self.asked = None;
        self.reading = None;
        self.jump = None;
        if let Some(file) = self.file.take() {
            file.release(cx);
        }
        self.git.asked = None;
        self.git.patch = None;
        self.file_error = None;
        self.drop_find(cx);
        self.encodings = None;
    }

    fn copy_path(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.chosen_path() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn copy_text(&self, cx: &mut Context<Self>) {
        if let Some(code) = self.code() {
            let text = code.read(cx).file().to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Stop what loads, or else leave the text, or else close it.
    fn escape(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.busy() {
            self.loading = None;
            self.git.loading = None;
            self.reading = None;
            self.goal = None;
            self.jump = None;
            self.stale = false;
            self.anew = false;
            self.ask_for_shown();
            if let Some(tree) = &mut self.tree {
                tree.settle();
            }
        } else if self.text_focus.is_focused(w) {
            w.focus(&self.focus, cx);
        } else if self.file.is_some() || self.git.patch.is_some() || self.file_error.is_some() {
            self.leave_file(w, cx);
        } else if self.search.is_some() {
            self.close_search(cx);
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn busy(&self) -> bool {
        self.loading.is_some() || self.reading.is_some() || self.git.loading.is_some()
    }

    /// The text takes Tab for itself, and the field for a search the arrows.
    fn capture_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.search_key(e, w, cx) {
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        let mods = e.keystroke.modifiers;
        if e.keystroke.key != "tab" || !mods.is_subset_of(&Modifiers::shift()) {
            return;
        }
        if self.editable() && self.text_focus.is_focused(w) {
            return; // It goes into the text, and Escape leads out of it.
        }
        if !self.focus.is_focused(w) {
            w.focus(&self.focus, cx);
        } else if self.code().is_some() {
            w.focus(&self.text_focus, cx);
        } else {
            return;
        }
        cx.stop_propagation();
        w.prevent_default();
    }

    /// Escape goes on to the window if there is nothing to stop or close.
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        let (in_text, used) = self.text_key(e, w, cx);
        let used = used
            || if mods == Modifiers::secondary_key(cx) && key == "c" && !in_text {
                self.copy_path(cx);
                true
            } else if crate::context_menu::matches_shortcut(e, "Ctrl+S") && self.editable() {
                if !e.is_held {
                    self.save(cx);
                }
                true
            } else if mods != Modifiers::default() {
                false
            } else {
                match key {
                    "escape" => self.escape(w, cx),
                    "f5" if !e.is_held => {
                        self.refresh(cx);
                        true
                    }
                    _ if in_text => false,
                    _ if self.git.mode != Mode::Files => self.git_key(key, e.is_held, w, cx),
                    _ => self.tree_key(key, e.is_held, w, cx),
                }
            };
        if used {
            cx.stop_propagation();
        }
    }

    fn tree_key(&mut self, key: &str, held: bool, w: &mut Window, cx: &mut Context<Self>) -> bool {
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
                self.up(w, cx);
                return true;
            }
            ("enter", Some(at)) if !held => {
                self.choose(at, w, cx);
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
        // Another folder can have the same path in it.
        let root = self.tree.as_ref().map(|tree| &tree.root.folder);
        div()
            .id(format!("host-entry {root:?} {path:?}"))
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
            .on_click(cx.listener(move |view, _, w, cx| {
                // The rows can have moved since they were drawn.
                let at = view.lines().iter().position(|line| line.path == path);
                if let Some(at) = at {
                    view.choose(at, w, cx);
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
        run: fn(&mut Self, &mut Window, &mut Context<Self>),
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
            .on_click(cx.listener(move |view, _, w, cx| run(view, w, cx)))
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
            // In a narrow dock the modes get a row of their own.
            .flex_wrap()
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
                    .min_w(px(100.))
                    .tooltip(tip(label.clone()))
                    .child(path_end(label)),
            )
            .when(above, |bar| {
                let hint = tr("Parent folder").into();
                bar.child(Self::tool("host-up", up, hint, ui, cx, Self::up))
            })
            .children(folder.is_some().then(|| {
                let search = crate::icons::search().size(px(15.));
                tool(
                    "Search files",
                    div().child(search.text_color(rgb(ui.muted))),
                    ui,
                )
                .on_click(cx.listener(|view, _, w, cx| view.open_search(w, cx)))
            }))
            .child(Self::tool(
                "host-refresh",
                again,
                format!("{}    F5", tr("Refresh")),
                ui,
                cx,
                |view, _, cx| view.refresh(cx),
            ))
            .child(
                Self::tool(
                    "host-copy",
                    copy,
                    tr("Copy path").into(),
                    ui,
                    cx,
                    |view, _, cx| view.copy_path(cx),
                )
                .when(self.chosen_path().is_none(), |copy| {
                    crate::button::disabled(copy).opacity(0.35)
                }),
            )
            .child(self.modes(cx))
    }

    fn tree(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let pane = div().flex_1().min_h_0().flex().flex_col();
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
}

impl Render for HostView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let old = self.old_field.take();
        if old.is_some_and(|field| field.is_focused(w))
            || self.code().is_none() && self.text_focus.is_focused(w)
        {
            w.focus(&self.focus, cx);
        }
        let prefs = cx.global::<crate::theme::Preferences>();
        let ui = prefs.colors().ui();
        let lists = self.tree.iter().flat_map(|tree| tree.lists.values());
        let left_out = lists.fold(false, |some, list| some | list.left_out);
        let undecoded = self.file.as_ref().map_or(&None, |file| &file.undecoded);
        let errors = [
            &self.tree_error,
            &self.git.error,
            &self.file_error,
            undecoded,
        ];
        let mut errors: Vec<_> = errors.into_iter().flatten().collect();
        // Without a connection all say the same.
        errors.dedup();
        let errors = errors.into_iter().map(|text| notice(ui, text));
        let partial = if self.is_partial() {
            tr("Partial preview  ·  ")
        } else {
            ""
        };
        let state = self.mode(cx).map(|mode| format!("{partial}{mode}"));
        let percent = self.percent.filter(|_| self.reading.is_some());
        div()
            .id("host-files")
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(self.label(&HostPath::default()))
            .capture_key_down(cx.listener(Self::encoding_key))
            .capture_key_down(cx.listener(Self::capture_key))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, w, cx| {
                    // The text and the Find bar take it first.
                    if !w.default_prevented() {
                        w.focus(&view.focus, cx);
                    }
                }),
            )
            .bg(prefs.pane_background(ui.field))
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .text_color(rgb(ui.text))
            .child(self.bar(ui, cx))
            .children(errors)
            .map(|pane| match (&self.search, self.git.mode) {
                (Some(search), _) => pane.child(self.results(search, ui, cx)),
                (None, Mode::Files) => pane
                    .child(self.tree(ui, cx))
                    .children(left_out.then(|| notice(ui, tr("Some names are not shown.")))),
                (None, Mode::Changes | Mode::History) => pane.child(self.git_list(ui, cx)),
            })
            .children(self.git.patch.as_ref().map(|p| self.patch(p, ui, cx)))
            .children(self.file.as_ref().map(|file| self.preview(file, ui, cx)))
            .child(
                status_bar(ui, cx)
                    .justify_between()
                    .child(div().children(state.map(crate::speech::text)))
                    .children(self.busy().then(|| tr("Loading…")))
                    .children(percent.map(|percent| format!("{percent}%")))
                    .children(self.save_buttons(ui, cx)),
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
    fn a_text_of_the_host_has_a_limit() {
        assert_eq!(plain("a\nb"), "a�b");
        assert_eq!(plain(&"é".repeat(LONGEST + 1)), "é".repeat(LONGEST));
    }

    #[test]
    fn a_long_path_keeps_its_end() {
        assert_eq!(plain_path("/s/a\nb"), "/s/a�b");
        let long = format!("{}/name", "/é".repeat(LONGEST));
        let shown = plain_path(&long);
        assert!(shown.ends_with("/é/name") && shown.chars().count() == LONGEST);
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
