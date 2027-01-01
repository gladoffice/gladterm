//! Commands act on the captured entry, even if a directory refresh reorders the tree.
use super::archive::Extract;
use super::bookmarks::{Edit, List};
use super::dropdown::Place;
use super::look::Column;
use super::multi::Batch;
use super::navigation::{Folder, Visit, read_folder};
use super::transfer::{Change, Clip, Transfer};
use super::*;
use crate::context_menu::{Actions, matches_shortcut};
use crate::platform::shortcuts::{HIDDEN, IGNORED, VIEW};
use gpui::{KeyDownEvent, Modifiers, Pixels, Point, Window};

#[derive(Clone)]
pub(super) enum Action {
    Editor(Option<u64>),
    Open,
    Cd,
    External,
    Reveal,
    Related,
    Create(bool),
    CopyPath,
    CopyRelative,
    CopyName,
    CopyTree,
    Default(PathBuf),
    Show(PathBuf),
    Containing(PathBuf),
    SaveAs,
    Move,
    Rename,
    Bookmark(Edit),
    Trash,
    Extract(Extract),
    Compress,
    Store(Transfer),
    Paste,
    Mode(Mode),
    Sort(Column),
    Descending(bool),
    FoldersFirst,
    Hidden,
    Ignored,
    Column(Column),
    DefaultColumns,
    Filter,
    Duplicate,
    Checksums,
    /// Compare files with the list of this path.
    Verify,
    Properties,
}

pub(super) type Binding = (&'static str, &'static str, Action);
pub(super) const CONTAINING: &str = "Open containing folder";
pub(super) const OPEN_EXTERNAL: &str = "Open with default app";
const EXTERNAL: Binding = (OPEN_EXTERNAL, "Ctrl+Enter", Action::External);
const REVEAL: Binding = (CONTAINING, "Alt+R", Action::Reveal);
/// The label follows the bookmark.
const BOOKMARK: Binding = ("Add bookmark", "", Action::Bookmark(Edit::Add));
const FILE: &[Binding] = &[
    ("Open in Editor", "Enter", Action::Open),
    EXTERNAL,
    REVEAL,
    (Related::LABEL, Related::SHORTCUT, Action::Related),
    BOOKMARK,
];
const CD: Binding = ("Change terminal directory", "Alt+T", Action::Cd);
const FOLDER: &[Binding] = &[
    ("Set as root folder", "Enter", Action::Open),
    CD,
    EXTERNAL,
    REVEAL,
    BOOKMARK,
];
const PATH: Binding = ("Copy path", "Ctrl+Shift+C", Action::CopyPath);
const RELATIVE: Binding = ("Copy relative path", "Ctrl+Alt+C", Action::CopyRelative);
const NAME: Binding = ("Copy name", "Alt+C", Action::CopyName);
const PATHS: &[Binding] = &[PATH, RELATIVE, NAME];
const TREE: Binding = ("Copy file tree", "", Action::CopyTree);
const FOLDER_PATHS: &[Binding] = &[PATH, RELATIVE, NAME, TREE];
const CREATE: &[Binding] = &[
    ("New file", "Ctrl+N", Action::Create(false)),
    ("New folder", "Ctrl+Shift+N", Action::Create(true)),
];
const PASTE: Binding = ("Paste", "Ctrl+V", Action::Paste);
const CUT: Binding = ("Cut", "Ctrl+X", Action::Store(Transfer::Move));
const COPY: Binding = ("Copy", "Ctrl+C", Action::Store(Transfer::Copy));
const CLIPBOARD: &[Binding] = &[CUT, COPY, PASTE];
const MOVE: Binding = ("Move to…", "Ctrl+M", Action::Move);
const DUPLICATE: Binding = ("Duplicate", "Ctrl+D", Action::Duplicate);
const COMPRESS: Binding = ("Compress…", "", Action::Compress);
const ORGANIZE: &[Binding] = &[("Rename…", "F2", Action::Rename), DUPLICATE, MOVE, COMPRESS];
const TRASH: &[Binding] = &[("Move to Trash…", "Delete", Action::Trash)];
const CHECKSUMS: Binding = ("Checksums…", "", Action::Checksums);
pub(super) const PROPERTIES: &[Binding] =
    &[CHECKSUMS, ("Properties", "Alt+Enter", Action::Properties)];
/// The menu of the root. Keys reach it while nothing is selected, so commands
/// that could take away or copy the whole folder have none.
const ROOT: &[&[Binding]] = &[
    &[CD, EXTERNAL, REVEAL, BOOKMARK],
    &[PATH, NAME, TREE],
    CREATE,
    &[
        ("Cut", "", Action::Store(Transfer::Move)),
        ("Copy", "", Action::Store(Transfer::Copy)),
        PASTE,
    ],
    &[
        ("Rename…", "", Action::Rename),
        ("Duplicate", "", Action::Duplicate),
        ("Move to…", "", Action::Move),
        COMPRESS,
    ],
    &[("Move to Trash…", "", Action::Trash)],
    PROPERTIES,
];

fn groups(entries: &[Entry]) -> &'static [&'static [Binding]] {
    match entries {
        [_, _, ..] => &[
            PATHS,
            &[CUT, COPY],
            &[DUPLICATE, MOVE, COMPRESS],
            TRASH,
            &[CHECKSUMS],
        ],
        [e] if e.is_dir => &[
            FOLDER,
            FOLDER_PATHS,
            CREATE,
            CLIPBOARD,
            ORGANIZE,
            TRASH,
            PROPERTIES,
        ],
        [_] => &[FILE, PATHS, CREATE, CLIPBOARD, ORGANIZE, TRASH, PROPERTIES],
        [] => ROOT,
    }
}

pub(super) struct Menu {
    pub(super) entries: Batch,
    pub(super) actions: Actions<Action>,
    pub(super) place: Place,
}

impl Menu {
    pub(super) fn at_pointer(actions: Actions<Action>) -> Self {
        Self {
            entries: Batch::default(),
            actions,
            place: Place::Pointer,
        }
    }
}

impl Views {
    pub(crate) fn pin_directory(&mut self, cx: &mut Context<Self>) {
        self.follow = Follow::Fixed;
        cx.notify();
    }

    pub(crate) fn files_closed(&mut self, cx: &mut Context<Self>) {
        if matches!(self.follow, Follow::Files(_)) {
            self.cancel_navigation();
            self.pin_directory(cx);
            self.notice = Some(format!("{} · {}", tr("Files"), tr("Fixed folder")));
        }
    }

    pub(crate) fn follow_directory(
        &mut self,
        path: Result<PathBuf, String>,
        cx: &mut Context<Self>,
    ) {
        if self.kind == Kind::Files && path.as_ref() != Ok(&self.root) {
            self.menu = None;
        }
        self.cancel_navigation();
        self.notice = None;
        match path {
            Ok(path) => self.follow_path(path, cx),
            Err(error) => self.notice = Some(error),
        }
        cx.notify();
    }

    pub(crate) fn mode_label(mode: &Follow) -> String {
        match mode {
            Follow::Files(_) => tr("Files").into(),
            Follow::Fixed | Follow::Auto => tr("Fixed folder").into(),
            Follow::Active => tr("Active terminal in this window").into(),
            Follow::Session { id, .. } => crate::tabs::session_title(*id),
            Follow::Closed => format!("{} · {}", tr("Fixed folder"), tr("Session closed")),
        }
    }

    fn editors(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let choices = instances::choices(&cx.entity(), cx);
        let mut actions = Actions::wide(position);
        let selected = self
            .editor_target
            .filter(|id| choices.iter().any(|(i, _, _)| i == id));
        actions
            .push(tr("Most recent editor"), "", Some(Action::Editor(None)))
            .checked = selected.is_none();
        for (id, label, other) in choices {
            let suffix = if other { tr("Another window") } else { "" };
            actions
                .push(label, suffix, Some(Action::Editor(Some(id))))
                .checked = selected == Some(id);
        }
        self.menu = Some(Menu::at_pointer(actions));
        cx.notify();
    }

    pub(super) fn root_menu(
        &mut self,
        event: &gpui::MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.prevent_default();
        cx.stop_propagation();
        self.entry_menu(None, event.position, cx);
    }

    /// Whether `action` can run on `entries`, or on the root if there are none.
    fn available(&self, action: &Action, entries: &[Entry], cx: &gpui::App) -> bool {
        match action {
            Action::Paste => Clip::get(cx).is_some(),
            // The top of a file system has no name and stays where it is.
            Action::CopyName
            | Action::Store(_)
            | Action::Rename
            | Action::Duplicate
            | Action::Move
            | Action::Compress
            | Action::Trash => !entries.is_empty() || self.root.file_name().is_some(),
            _ => true,
        }
    }

    pub(super) fn entry_menu(
        &mut self,
        entry: Option<Entry>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let entries = if let Some(item) = &entry {
            if !self.multi.contains(item) {
                self.multi.clear();
            }
            self.selection = Some(item.path.clone());
            self.multi.batch(item)
        } else {
            Batch::default()
        };
        let mut actions = Actions::wide(position);
        for (group, &items) in groups(&entries).iter().enumerate() {
            for (i, (label, shortcut, action)) in items.iter().enumerate() {
                if matches!(action, Action::Compress)
                    && let [item] = &*entries
                    && super::archive::named_like_one(item)
                {
                    let mut rows = Actions::wide(position);
                    for how in Extract::ALL {
                        rows.push(how.label(&item.path), "", Some(Action::Extract(how)));
                    }
                    actions.submenu(tr("Extract"), rows);
                }
                if matches!(action, Action::Checksums)
                    && let [item] = &*entries
                    && !item.is_dir
                    && crate::checksums::named_like_one(&item.path)
                {
                    let row = actions.push(tr("Verify checksums…"), "", Some(Action::Verify));
                    row.divider = group > 0;
                    let row = actions.push(tr(label), *shortcut, Some(action.clone()));
                    row.divider = false;
                    continue;
                }
                let enabled = self.available(action, &entries, cx);
                let danger = matches!(action, Action::Trash);
                let (label, action) = if matches!(action, Action::Bookmark(_)) {
                    let (list, path) = match entries.first() {
                        Some(item) => (bookmarks::list_of(item, cx), &item.path),
                        None => (List::Folders, &self.root),
                    };
                    let (label, edit) = bookmarks::change_of(list, path, cx);
                    (label, Action::Bookmark(edit))
                } else {
                    (tr(label), action.clone())
                };
                let row = actions.push(label, *shortcut, enabled.then_some(action));
                row.divider = group > 0 && i == 0;
                row.danger = danger;
            }
        }
        self.menu = Some(Menu {
            entries,
            ..Menu::at_pointer(actions)
        });
        cx.notify();
    }

    pub(crate) fn files_menu_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.folder_menu_key(e, w, cx) {
            return true;
        }
        if let Some(handled) = self.dropdown_key(e, w, cx) {
            return handled;
        }
        let Some(menu) = &mut self.menu else {
            return false;
        };
        if let Some(action) = menu.actions.key(e) {
            self.menu_command(action, w, cx);
        } else {
            cx.notify();
        }
        true
    }

    pub(super) fn menu_command(
        &mut self,
        action: Option<Action>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.menu.take() else { return };
        cx.notify();
        if let Place::Focused(Some(previous)) = &menu.place {
            w.focus(previous, cx);
        }
        if let Some(action) = action {
            self.apply(action, menu.entries, w, cx);
        }
    }

    pub(crate) fn tree_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = e.keystroke.key.as_str();
        let plain = e.keystroke.modifiers == Modifiers::default();
        let shift = e.keystroke.modifiers == Modifiers::shift();
        if matches_shortcut(e, "Ctrl+A") {
            if !e.is_held {
                self.select_all_rows(cx);
            }
            return true;
        }
        if matches_shortcut(e, HIDDEN) {
            if !e.is_held {
                self.toggle_hidden(cx);
            }
            return true;
        }
        if matches_shortcut(e, IGNORED) {
            if !e.is_held {
                self.toggle_ignored(cx);
            }
            return true;
        }
        if matches_shortcut(e, "Ctrl+F") {
            self.open_filter(w, cx);
            return true;
        }
        if matches_shortcut(e, VIEW) {
            if !e.is_held {
                self.look_menu(self.below_bar(), cx);
            }
            return true;
        }
        if plain && key == "menu" || shift && key == "f10" {
            if !e.is_held {
                let mut rows = self.tree.iter().map(|(_, item)| item);
                let entry = rows.find(|item| Some(&item.path) == self.selection.as_ref());
                let entry = entry.map(|item| item.as_ref().clone());
                self.entry_menu(entry, self.below_bar(), cx);
            }
            return true;
        }
        for (keys, step) in [
            ("Alt+Left", "left"),
            ("Alt+Right", "right"),
            ("Alt+Up", "up"),
        ] {
            if matches_shortcut(e, keys) {
                self.step(step, cx);
                return true;
            }
        }
        if plain && key == "escape" && self.multi.active() {
            self.multi.clear();
            cx.notify();
            return true;
        }
        if plain
            && !matches!(
                key,
                "up" | "down"
                    | "left"
                    | "right"
                    | "home"
                    | "end"
                    | "pageup"
                    | "pagedown"
                    | "enter"
                    | "f2"
                    | "delete"
            )
        {
            return false;
        }
        let selected = self
            .tree
            .iter()
            .position(|(_, item)| Some(&item.path) == self.selection.as_ref());
        if (plain || shift) && !self.tree.is_empty() {
            let index = self.step_to(key, selected);
            if let Some(mut index) = index {
                if shift {
                    index = self.range_end(index, selected);
                    self.extend_selection(index, true, false, cx);
                } else {
                    self.multi.clear();
                    self.selection = Some(self.tree[index].1.path.clone());
                }
                self.scroll_to(index, gpui::ScrollStrategy::Nearest);
                cx.notify();
                return true;
            }
        }
        if plain && matches!(key, "left" | "right") {
            if let Some(i) = selected {
                self.fold(i, key == "right", cx);
            }
            return true;
        }
        let entries = selected
            .map(|i| self.multi.batch(&self.tree[i].1))
            .unwrap_or_default();
        let Some((_, _, action)) =
            groups(&entries)
                .iter()
                .flat_map(|group| group.iter())
                .find(|(_, keys, _)| {
                    // Full keyboards of a Mac have this key too.
                    matches_shortcut(e, keys) || plain && key == "delete" && *keys == "Delete"
                })
        else {
            return false;
        };
        if !e.is_held && self.available(action, &entries, cx) {
            self.apply(action.clone(), entries, w, cx);
        }
        true
    }

    fn apply(&mut self, action: Action, entries: Batch, w: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        self.drop_typed_address(cx);
        cx.notify();
        let Some(item) = entries.first().cloned() else {
            return self.apply_to_root(action, w, cx);
        };
        if matches!(
            action,
            Action::CopyPath | Action::CopyRelative | Action::CopyName | Action::CopyTree
        ) {
            // A tree that is still read must not replace the newer text.
            self.outline = None;
        }
        match action {
            Action::Editor(id) => self.editor_target = id,
            Action::Paste | Action::Create(_) => {
                let parent = if item.is_dir {
                    item.path
                } else {
                    item.path.parent().unwrap().to_owned()
                };
                if let Action::Create(is_dir) = action {
                    self.start_create(parent, is_dir, w, cx);
                } else if let Some(clip) = Clip::get(cx).cloned() {
                    let change = Change::Transfer(clip.transfer, parent);
                    let folders = clip.entries.iter().any(|item| item.is_dir);
                    self.review_change(clip.entries, change, folders, w, cx);
                }
            }
            Action::CopyTree => self.copy_tree(item.path, cx),
            Action::Mode(mode) => self.set_mode(mode, cx),
            Action::Sort(column) => self.change_look(
                |look| {
                    look.descending &= look.sort == column;
                    look.sort = column;
                },
                cx,
            ),
            Action::Descending(descending) => {
                self.change_look(|look| look.descending = descending, cx)
            }
            Action::FoldersFirst => {
                self.change_look(|look| look.folders_first = !look.folders_first, cx)
            }
            Action::Hidden => self.toggle_hidden(cx),
            Action::Ignored => self.toggle_ignored(cx),
            Action::Column(column) => self.change_look(|look| look.toggle(column), cx),
            Action::DefaultColumns => self.change_look(|look| look.columns = Look::columns(), cx),
            Action::Filter => self.open_filter(w, cx),
            Action::Checksums => self.show_checksums(&super::multi::roots(&entries), w, cx),
            Action::Verify => self.verify_checksums(item.path, w, cx),
            Action::Properties => self.show_properties(item.path, item.is_dir, w, cx),
            Action::Duplicate => {
                let entries = super::multi::roots(&entries);
                self.change_entries(entries, Change::Duplicate, None, cx);
            }
            Action::Extract(how) => self.extract(item.path, how, w, cx),
            Action::Compress => self.ask_compress(super::multi::roots(&entries), w, cx),
            Action::Default(path) => self.open_external(path, cx),
            Action::Show(path) => cx.emit(ShowInFiles(path)),
            Action::Containing(path) => self.open_containing(path, cx),
            Action::SaveAs => self.save_as(w, cx),
            Action::CopyPath | Action::CopyRelative | Action::CopyName => {
                let paths: Option<Vec<_>> = entries
                    .iter()
                    .map(|item| {
                        let path = &item.path;
                        match action {
                            Action::CopyName => path.file_name().unwrap(),
                            Action::CopyRelative => {
                                path.strip_prefix(&self.root).unwrap_or(path).as_os_str()
                            }
                            _ => path.as_os_str(),
                        }
                        .to_str()
                    })
                    .collect();
                match paths {
                    Some(paths) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(paths.join("\n")))
                    }
                    None => self.notice = Some(tr("Cannot copy a non-UTF-8 path.").into()),
                }
            }
            Action::Move | Action::Rename | Action::Trash => {
                use super::navigation::Operation;
                let operation = match action {
                    Action::Move => Operation::Move,
                    Action::Rename => Operation::Rename,
                    _ => Operation::Trash,
                };
                self.ask_change(entries, operation, w, cx)
            }
            Action::Bookmark(edit) => self.edit_entry_bookmark(item, edit, cx),
            Action::Store(transfer) => Clip::store(&entries, transfer, cx),
            Action::Cd => cx.emit(Cd(item.path)),
            Action::Related => cx.emit(Related(item.path)),
            Action::Open => {
                if item.is_dir {
                    self.navigate(item.path, cx)
                } else if item.link {
                    self.open_link(item.path, Open::Go, cx)
                } else {
                    self.open_file(item.path, cx)
                }
            }
            Action::External | Action::Reveal => {
                let mut path = item.path;
                if matches!(action, Action::Reveal) {
                    path.pop();
                }
                self.open_external(path, cx);
            }
        }
    }

    fn apply_to_root(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        if !self.available(&action, &[], cx) {
            return;
        }
        let path = self.root.clone();
        if !matches!(
            action,
            Action::Store(_)
                | Action::Rename
                | Action::Duplicate
                | Action::Move
                | Action::Compress
                | Action::Trash
        ) {
            let root = Entry {
                inode: 0,
                details: None,
                path,
                is_dir: true,
                link: false,
            };
            return self.apply(action, Arc::from([root]), w, cx);
        }
        // These check that it is still the same folder.
        let job = cx.background_spawn(async move {
            Entry::read(&path).map_err(|e| msg("Cannot list {}. {}", &[&path.display(), &e]))
        });
        cx.spawn_in(w, async move |this, cx| {
            let root = job.await;
            let _ = this.update_in(cx, |v, w, cx| match root {
                Ok(root) if root.path == v.root => v.apply(action, Arc::from([root]), w, cx),
                Ok(_) => {}
                Err(error) => {
                    v.notice = Some(error);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A file link keeps the current root. A folder link navigates to its target.
    pub(super) fn open_link(&mut self, link: PathBuf, how: Open, cx: &mut Context<Self>) {
        self.selection = Some(link.clone());
        self.multi.clear();
        let selected = Some(link.clone());
        let address = self.nav.address.read(cx).text().to_owned();
        let job = cx.background_spawn(async move {
            let read = || {
                // The folder around a file can be unreadable.
                let folder = read_folder(&link, Visit::File)?;
                if folder.file.is_none() {
                    std::fs::read_dir(&folder.root)?;
                }
                Ok(folder)
            };
            read().map_err(|e: std::io::Error| msg("Cannot list {}. {}", &[&link.display(), &e]))
        });
        // Going somewhere else in the meantime wins over a slow target.
        self.nav.pending = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.cancel_navigation();
                cx.notify();
                // So does another entry or a path that somebody types.
                let field = v.nav.address.read(cx);
                if v.selection != selected
                    || v.multi.active()
                    || field.canceling_composition()
                    || field.text() != address
                {
                    return;
                }
                match result {
                    Ok(folder) if folder.file.is_none() => {
                        v.line._task = None;
                        v.show_folder(folder, Visit::Manual, cx)
                    }
                    Ok(Folder { root, file, .. }) => {
                        let path = file.unwrap();
                        let root = if path.starts_with(&v.root) {
                            v.root.clone()
                        } else {
                            root
                        };
                        cx.emit(OpenFile {
                            root,
                            path,
                            how,
                            location: None,
                        });
                    }
                    Err(error) => v.notice = Some(error),
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn open_external(&mut self, path: PathBuf, cx: &Context<Self>) {
        self.nav.file_error = None;
        let file = path.clone();
        let job = cx.background_spawn(async move { crate::platform::files::open_default(&path) });
        cx.spawn(async move |this, cx| {
            if let Err(e) = job.await {
                let _ = this.update(cx, |v, cx| {
                    let error = if cfg!(target_os = "linux") {
                        msg("Check the default app and GIO. {}", &[&e])
                    } else {
                        msg("Cannot open {}. {}", &[&super::filename(&file), &e])
                    };
                    match v.kind {
                        super::Kind::Editor if v.file.as_ref() == Some(&file) => {
                            v.nav.file_error = Some(error)
                        }
                        super::Kind::Editor => {}
                        _ => v.notice = Some(error),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn open_containing(&mut self, path: PathBuf, cx: &Context<Self>) {
        self.nav.file_error = None;
        let job = cx.background_spawn(async move {
            // The file manager selects a file it can open, otherwise show the folder.
            if crate::platform::files::open_no_follow(&path).is_ok() {
                return Ok(path);
            }
            let folder = path.parent().unwrap_or(&path);
            std::fs::read_dir(folder)
                .map(|_| folder.to_owned())
                .map_err(|e| msg("Cannot list {}. {}", &[&folder.display(), &e]))
        });
        cx.spawn(async move |this, cx| {
            let target = job.await;
            let _ = this.update(cx, |v, cx| {
                match target {
                    Ok(path) => cx.reveal_path(&path),
                    Err(error) => v.nav.file_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Both rows of every view of Git: its own buttons from `git_bar` with the
    /// branch, then the folder.
    pub(super) fn git_toolbar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let bar = self.git_bar(ui, cx).children(self.branch_label(ui));
        self.measured(div().flex_none().flex().flex_col().child(bar))
            .child(self.path_row(self.folder_field(cx), ui, cx))
            .when_some(self.notice.as_ref(), |d, text| d.child(notice(ui, text)))
    }

    /// Open the menu of a button with the keyboard on it. The arrow keys must
    /// reach the menu, so the pane gets the keyboard first.
    pub(super) fn by_key(
        cx: &Context<Self>,
        open: impl Fn(&mut Self, Point<Pixels>, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl FnOnce(Stateful<Div>) -> Stateful<Div> {
        let view = cx.entity().downgrade();
        move |button| {
            crate::button::on_key_press(button, move |at, w, cx| {
                let _ = view.update(cx, |v, cx| {
                    if let Some(focus) = &v.pane_focus {
                        w.focus(focus, cx);
                    }
                    open(v, at, w, cx);
                });
            })
        }
    }

    /// The menu of the root, which has no row of its own.
    pub(super) fn root_button(&self, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        tool("Folder actions", crate::icon!("menu", 16.), ui)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::root_menu))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::root_menu))
            .map(Self::by_key(cx, |v, at, _, cx| v.entry_menu(None, at, cx)))
    }

    /// A button with an arrow that opens a menu below the pointer.
    pub(super) fn dropdown_button(
        &self,
        label: &'static str,
        hint: String,
        face: Div,
        ui: UiColors,
        cx: &Context<Self>,
        open: fn(&mut Self, Point<Pixels>, &mut Context<Self>),
    ) -> Stateful<Div> {
        crate::button::button(label, label)
            .flex_none()
            .flex()
            .items_center()
            .min_h(px(24.))
            .px_1()
            .rounded_md()
            .bg(rgb(ui.control))
            .hover(move |s| s.bg(rgb(ui.hover)))
            .when(self.menu.is_none(), |s| s.tooltip(tip(hint)))
            .child(face)
            .child(super::chevron(true, ui.muted))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    open(v, e.position, cx);
                }),
            )
            .map(Self::by_key(cx, move |v, at, _, cx| open(v, at, cx)))
    }

    pub(super) fn browser_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let selected = self
            .editor_target
            .filter(|id| instances::target(Some(*id), cx).is_some_and(|(active, _)| active == *id));
        let number = selected.and_then(|id| instances::number(Kind::Editor, id, cx));
        let hint = if selected.is_some() {
            number.map_or_else(
                || tr("Editor").to_owned(),
                |n| format!("{} {n}", tr("Editor")),
            )
        } else {
            tr("Most recent editor").to_owned()
        };
        let target = tr("Choose which editor opens files");
        let editor = crate::icon!("code-xml", 16.).text_color(rgb(if selected.is_some() {
            ui.link
        } else {
            ui.text
        }));
        let face = div()
            .flex()
            .items_center()
            .child(editor)
            .children(number.map(|n| n.to_string()));
        let tools = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .gap(px(2.))
            .children(self.history_buttons(ui, cx))
            .child(self.refresh_button(ui, cx))
            .child(self.look_button(ui, cx))
            .child(self.dropdown_button(
                target,
                format!("{target} · {hint}"),
                face,
                ui,
                cx,
                Self::editors,
            ))
            .child(tool_if(
                self.dirs.len() > 1,
                "Collapse all folders",
                crate::icon!("chevrons-down-up", 16.),
                ui,
                cx,
                Self::collapse_folders,
            ));
        // All of it fits into the usual width of the dock, also with the number of
        // an editor. A narrower one wraps it.
        let bar = strip(ui, cx).pl_1().pr_0().py_1().child(tools);
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(self.measured(bar))
            .child(self.navigation_bar(ui, cx))
    }
}

pub(super) fn tool(label: &'static str, icon: gpui::Div, ui: UiColors) -> Stateful<Div> {
    tool_icon(label, icon, ui).tooltip(tip(tr(label)))
}

/// A tool that stands dimmed in its place while it has nothing to do.
pub(super) fn tool_if(
    enabled: bool,
    label: &'static str,
    icon: gpui::Div,
    ui: UiColors,
    cx: &Context<Views>,
    press: impl Fn(&mut Views, &mut Context<Views>) + 'static,
) -> Stateful<Div> {
    tool(label, icon, ui)
        .when(!enabled, |s| crate::button::disabled(s).opacity(0.35))
        .when(enabled, |s| {
            s.on_click(cx.listener(move |v, _, _, cx| press(v, cx)))
        })
}

pub(super) fn tool_icon(label: &'static str, icon: gpui::Div, ui: UiColors) -> Stateful<Div> {
    crate::button::button(label, tr(label))
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_color(rgb(ui.text))
        .hover(move |s| s.bg(rgb(ui.hover)))
        .child(icon)
}
