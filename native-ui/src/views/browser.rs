//! Commands act on the captured entry, even if a directory refresh reorders the tree.
use super::dropdown::Place;
use super::look::Column;
use super::multi::Batch;
use super::transfer::{Change, Clip, Transfer};
use super::*;
use crate::context_menu::{Actions, matches_shortcut};
use crate::platform::shortcuts::{HIDDEN, VIEW};
use gpui::{KeyDownEvent, Modifiers, Pixels, Point, Window};

#[derive(Clone)]
pub(super) enum Action {
    Follow(Follow),
    Project(super::project::Choice),
    PickProject,
    Mount(PathBuf),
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
    Collapse,
    Default(PathBuf),
    Show(PathBuf),
    Containing(PathBuf),
    SaveAs,
    Move,
    Rename,
    Trash,
    Store(Transfer),
    Paste,
    Mode(Mode),
    Sort(Column),
    Descending(bool),
    FoldersFirst,
    Hidden,
    Column(Column),
    DefaultColumns,
    Filter,
    Duplicate,
    Properties,
}

type Binding = (&'static str, &'static str, Action);
pub(super) const COPY_TREE: &str = "Copy file tree";
pub(super) const CONTAINING: &str = "Open containing folder";
pub(super) const OPEN_EXTERNAL: &str = "Open with default app";
const EXTERNAL: Binding = (OPEN_EXTERNAL, "Ctrl+Enter", Action::External);
const REVEAL: Binding = (CONTAINING, "Alt+R", Action::Reveal);
const FILE: &[Binding] = &[
    ("Open in Editor", "Enter", Action::Open),
    EXTERNAL,
    REVEAL,
    (Related::LABEL, Related::SHORTCUT, Action::Related),
];
const FOLDER: &[Binding] = &[
    ("Open folder", "Enter", Action::Open),
    ("Change terminal directory", "Alt+T", Action::Cd),
    EXTERNAL,
    REVEAL,
];
const PATH: Binding = ("Copy path", "Ctrl+Shift+C", Action::CopyPath);
const RELATIVE: Binding = ("Copy relative path", "Ctrl+Alt+C", Action::CopyRelative);
const NAME: Binding = ("Copy name", "Alt+C", Action::CopyName);
const PATHS: &[Binding] = &[PATH, RELATIVE, NAME];
const FOLDER_PATHS: &[Binding] = &[PATH, RELATIVE, NAME, (COPY_TREE, "", Action::CopyTree)];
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
const ORGANIZE: &[Binding] = &[("Rename…", "F2", Action::Rename), DUPLICATE, MOVE];
const TRASH: &[Binding] = &[("Move to Trash…", "Delete", Action::Trash)];
const PROPERTIES: &[Binding] = &[("Properties", "Alt+Enter", Action::Properties)];

fn groups(entries: &[Entry]) -> &'static [&'static [Binding]] {
    match entries {
        [_, _, ..] => &[PATHS, &[CUT, COPY], &[DUPLICATE, MOVE], TRASH],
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
        [] => &[CREATE, &[PASTE], PROPERTIES],
    }
}

pub(super) struct Menu {
    pub(super) entries: Batch,
    pub(super) actions: Actions<Action>,
    pub(super) place: Place,
    pub(super) _loading: Option<Task<()>>,
}

impl Menu {
    pub(super) fn at_pointer(actions: Actions<Action>, loading: Option<Task<()>>) -> Self {
        Self {
            entries: Batch::default(),
            actions,
            place: Place::Pointer,
            _loading: loading,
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
        if self.kind == Kind::Files {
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
            Follow::Auto => format!("{} · {} / {}", tr("Auto"), tr("Files"), tr("Terminal")),
            Follow::Files(_) => tr("Files").into(),
            Follow::Fixed => tr("Fixed folder").into(),
            Follow::Active => tr("Active terminal in this window").into(),
            Follow::Session { id, .. } => crate::tabs::session_title(*id),
            Follow::Closed => tr("Session closed").into(),
        }
    }

    fn modes(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let mut actions = Actions::wide(position);
        let git = self.kind == Kind::Git;
        if git {
            actions
                .push(
                    Self::mode_label(&Follow::Auto),
                    "",
                    Some(Action::Follow(Follow::Auto)),
                )
                .checked = self.follow == Follow::Auto;
        }
        for mode in [Follow::Fixed, Follow::Active] {
            let checked = self.follow == mode;
            actions
                .push(Self::mode_label(&mode), "", Some(Action::Follow(mode)))
                .checked = checked;
        }
        if git {
            for (id, label, other) in instances::choices(Kind::Files, &cx.entity(), cx) {
                let suffix = if other { tr("Another window") } else { "" };
                actions
                    .push(label, suffix, Some(Action::Follow(Follow::Files(id))))
                    .checked = self.follow == Follow::Files(id);
            }
        }
        // Query on opening, including sessions started in other processes.
        // The menu owns the pending load so closing it cancels delivery.
        let mounts =
            (!git).then(|| cx.background_spawn(async { crate::platform::ssh::mounts::folders() }));
        let sessions = self.local_service.clone().map(|socket| {
            cx.background_spawn(async move { crate::wire::SessionList::named(&socket).await })
        });
        let loading = cx.spawn(async move |this, cx| {
            if let Some(sessions) = sessions {
                let result = sessions.await;
                let _ = this.update(cx, |v, cx| {
                    let Some(menu) = &mut v.menu else { return };
                    match result {
                        Ok(list) => {
                            let instance = gpui::SharedString::from(list.instance);
                            for entry in list.entries.into_iter().filter(|s| s.exit.is_none()) {
                                let mode = Follow::Session {
                                    instance: instance.clone(),
                                    id: entry.id,
                                };
                                let label = crate::tabs::entry_name(&entry);
                                let checked = v.follow == mode;
                                menu.actions
                                    .push(label, "", Some(Action::Follow(mode)))
                                    .checked = checked;
                            }
                        }
                        Err(_) => {
                            menu.actions.push(
                                tr("Connection lost. Check the session list."),
                                "",
                                None,
                            );
                        }
                    }
                    cx.notify();
                });
            }
            let Some(mounts) = mounts else { return };
            let mounts = mounts.await;
            if mounts.is_empty() {
                return;
            }
            let _ = this.update(cx, |v, cx| {
                let Some(menu) = &mut v.menu else { return };
                menu.actions
                    .push(tr("Mounted remote folders"), "", None)
                    .divider = true;
                for mount in mounts {
                    let checked = v.follow == Follow::Fixed && v.root == mount.path;
                    menu.actions
                        .push(mount.label, mount.protocol, Some(Action::Mount(mount.path)))
                        .checked = checked;
                }
                cx.notify();
            });
        });
        self.menu = Some(Menu::at_pointer(actions, Some(loading)));
        cx.notify();
    }

    fn editors(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let choices = instances::choices(Kind::Editor, &cx.entity(), cx);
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
        self.menu = Some(Menu::at_pointer(actions, None));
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
                let enabled = !matches!(action, Action::Paste) || Clip::get(cx).is_some();
                let label = if matches!(action, Action::Open)
                    && self.follow == Follow::Fixed
                    && entry.as_ref().is_some_and(|e| e.is_dir)
                {
                    "Set as root folder"
                } else {
                    label
                };
                let row = actions.push(tr(label), *shortcut, enabled.then(|| action.clone()));
                row.divider = group > 0 && i == 0;
                row.danger = matches!(action, Action::Trash);
            }
        }
        self.menu = Some(Menu {
            entries,
            ..Menu::at_pointer(actions, None)
        });
        cx.notify();
    }

    pub(crate) fn files_menu_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(handled) = self.dropdown_key(e, w, cx) {
            return handled;
        }
        if self.menu.is_none() {
            return self.project_key(e, w, cx);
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
        if let Place::Focused(Some(previous)) | Place::Line(Some(previous)) = &menu.place {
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
        if !e.is_held && (!matches!(action, Action::Paste) || Clip::get(cx).is_some()) {
            self.apply(action.clone(), entries, w, cx);
        }
        true
    }

    fn apply(&mut self, action: Action, entries: Batch, w: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        self.drop_typed_address(cx);
        cx.notify();
        match (action, entries.first().cloned()) {
            (Action::Editor(id), _) => self.editor_target = id,
            (Action::Mount(path), _) => {
                self.pin_directory(cx);
                self.navigate(path, cx);
            }
            (Action::Project(choice), _) => self.choose_project(choice, cx),
            (Action::PickProject, _) => self.pick_project(cx),
            (Action::Follow(mode), _) => {
                self.cancel_navigation();
                self.follow = mode;
                self.restore_address(cx);
            }
            (action @ (Action::Paste | Action::Create(_)), target) => {
                let parent = match target {
                    Some(item) if item.is_dir => item.path,
                    Some(item) => item.path.parent().unwrap().to_owned(),
                    None => self.root.clone(),
                };
                if let Action::Create(is_dir) = action {
                    self.start_create(parent, is_dir, w, cx);
                } else if let Some(clip) = Clip::get(cx).cloned() {
                    let change = Change::Transfer(clip.transfer, parent);
                    let folders = clip.entries.iter().any(|item| item.is_dir);
                    self.review_change(clip.entries, change, folders, w, cx);
                }
            }
            (Action::CopyTree, target) => self.copy_tree(
                target.map_or_else(|| self.root.clone(), |item| item.path),
                cx,
            ),
            (Action::Collapse, _) => self.collapse_folders(cx),
            (Action::Mode(mode), _) => self.set_mode(mode, cx),
            (Action::Sort(column), _) => self.change_look(
                |look| {
                    look.descending &= look.sort == column;
                    look.sort = column;
                },
                cx,
            ),
            (Action::Descending(descending), _) => {
                self.change_look(|look| look.descending = descending, cx)
            }
            (Action::FoldersFirst, _) => {
                self.change_look(|look| look.folders_first = !look.folders_first, cx)
            }
            (Action::Hidden, _) => self.toggle_hidden(cx),
            (Action::Column(column), _) => self.change_look(|look| look.toggle(column), cx),
            (Action::DefaultColumns, _) => {
                self.change_look(|look| look.columns = Look::columns(), cx)
            }
            (Action::Filter, _) => self.open_filter(w, cx),
            (Action::Properties, target) => {
                let (path, is_dir) = target.map_or_else(
                    || (self.root.clone(), true),
                    |item| (item.path, item.is_dir),
                );
                self.show_properties(path, is_dir, w, cx);
            }
            (Action::Duplicate, Some(_)) => {
                let entries = super::multi::roots(&entries);
                self.change_entries(entries, Change::Duplicate, None, cx);
            }
            (Action::Default(path), _) => self.open_external(path, cx),
            (Action::Show(path), _) => cx.emit(ShowInFiles(path)),
            (Action::Containing(path), _) => self.open_containing(path, cx),
            (Action::SaveAs, _) => self.save_as(w, cx),
            (_, None) => unreachable!("other commands need an entry"),
            (action @ (Action::CopyPath | Action::CopyRelative | Action::CopyName), Some(_)) => {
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
            (action @ (Action::Move | Action::Rename | Action::Trash), Some(_)) => {
                use super::navigation::Operation;
                let operation = match action {
                    Action::Move => Operation::Move,
                    Action::Rename => Operation::Rename,
                    _ => Operation::Trash,
                };
                self.ask_change(entries, operation, w, cx)
            }
            (Action::Store(transfer), Some(_)) => Clip::store(&entries, transfer, cx),
            (Action::Cd, Some(item)) => cx.emit(Cd(item.path)),
            (Action::Related, Some(item)) => cx.emit(Related(item.path)),
            (Action::Open, Some(item)) => {
                if item.is_dir {
                    self.navigate(item.path, cx)
                } else if item.link {
                    self.open_link(item.path, Open::Go, cx)
                } else {
                    self.open_file(item.path, cx)
                }
            }
            (action @ (Action::External | Action::Reveal), Some(item)) => {
                let mut path = item.path;
                if matches!(action, Action::Reveal) {
                    path.pop();
                }
                self.open_external(path, cx);
            }
        }
    }

    /// Follow a link where it leads. Opening its target must not change the root.
    pub(super) fn open_link(&mut self, link: PathBuf, how: Open, cx: &mut Context<Self>) {
        self.selection = Some(link.clone());
        self.multi.clear();
        let job = cx.background_spawn(async move {
            let target = crate::platform::files::canonicalize(&link)
                .map_err(|e| msg("Cannot list {}. {}", &[&link.display(), &e]))?;
            let is_dir = target.is_dir();
            Ok::<_, String>((target, is_dir))
        });
        // Going somewhere else in the meantime wins over a slow target.
        self.nav.pending = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.cancel_navigation();
                match result {
                    Ok((path, true)) => v.navigate(path, cx),
                    Ok((path, false)) => {
                        let inside = path.starts_with(&v.root);
                        let root = path.parent().filter(|_| !inside).unwrap_or(&v.root);
                        cx.emit(OpenFile {
                            root: root.to_owned(),
                            path,
                            how,
                            location: None,
                        });
                    }
                    Err(error) => v.notice = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn open_external(&self, path: PathBuf, cx: &Context<Self>) {
        let file = path.clone();
        let job = cx.background_spawn(async move { crate::platform::files::open_default(&path) });
        cx.spawn(async move |this, cx| {
            if let Err(e) = job.await {
                let _ = this.update(cx, |v, cx| {
                    let error = if cfg!(windows) {
                        msg("Cannot open {}. {}", &[&super::filename(&file), &e])
                    } else {
                        msg("Check the default app and GIO. {}", &[&e])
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

    fn open_containing(&self, path: PathBuf, cx: &Context<Self>) {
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

    pub(super) fn git_toolbar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(self.git_bar(ui, cx))
            .when_some(self.notice.as_ref(), |d, text| d.child(note(ui, text)))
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

    pub(super) fn git_location(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let label = Self::mode_label(&self.follow);
        let choose = tr("Choose which terminal to follow");
        let icon = match self.follow {
            Follow::Fixed => crate::icon!("pin", 16.),
            Follow::Active | Follow::Session { .. } | Follow::Closed => {
                crate::icon!("terminal", 16.)
            }
            Follow::Auto | Follow::Files(_) => crate::icon!("folder-open", 16.),
        };
        let own = self.own_hint();
        let number = match self.follow {
            Follow::Files(id) => instances::number(Kind::Files, id, cx).map(|n| n.to_string()),
            Follow::Session { id, .. } => Some(id.to_string()),
            _ => None,
        };
        let room = self.line.room.clone();
        div()
            .flex()
            .flex_1()
            .min_w(px(200.))
            .items_center()
            .gap_1()
            .child(self.project_line(self.folder_field(cx), ui, cx))
            .child(
                crate::button::button("git-folder-source", label.clone())
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .px_1()
                    .rounded_md()
                    .bg(rgb(ui.control))
                    .hover(move |r| r.bg(rgb(ui.hover)))
                    .when(self.menu.is_none(), |s| {
                        let own = own.map(|hint| format!("\n{hint}"));
                        s.tooltip(tip(format!(
                            "{label}  ·  {choose}{}",
                            own.unwrap_or_default()
                        )))
                    })
                    .when(own.is_some(), |s| s.text_color(rgb(ui.warning)))
                    .child(icon)
                    .children(number)
                    .when(own.is_some() && self.line.room.get() >= px(420.), |s| {
                        s.gap_1().child(tr("Own folder"))
                    })
                    .child(super::chevron(true, ui.muted))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            v.focus_address(w, cx);
                            v.modes(e.position, cx);
                        }),
                    )
                    .map(Self::by_key(cx, |v, at, _, cx| v.modes(at, cx))),
            )
            .on_children_prepainted(move |children, w, _| {
                if let (Some(line), Some(source)) = (children.first(), children.last()) {
                    let width = line.union(source).size.width;
                    if room.replace(width) != width {
                        w.request_animation_frame();
                    }
                }
            })
    }

    pub(super) fn browser_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let label = gpui::SharedString::from(Self::mode_label(&self.follow));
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
        let own = self.own_hint();
        let bar = strip(ui, cx)
            .h(px(32.))
            .child(
                crate::button::reach(div().id("files-follow"))
                    .role(gpui::Role::Button)
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(ui.control))
                    .hover(move |r| r.bg(rgb(ui.hover)))
                    .aria_label(label.clone())
                    .when(self.menu.is_none(), |s| {
                        // A narrow pane cuts the label off.
                        let choose = tr("Choose which terminal to follow");
                        let own = own.map(|hint| format!("\n{hint}"));
                        s.tooltip(tip(format!(
                            "{label}  ·  {choose}{}",
                            own.unwrap_or_default()
                        )))
                    })
                    .when(own.is_some(), |s| s.text_color(rgb(ui.warning)))
                    .child(div().min_w_0().flex_1().truncate().child(label))
                    .child(super::chevron(true, ui.muted))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            v.modes(e.position, cx);
                        }),
                    )
                    .map(Self::by_key(cx, |v, at, _, cx| v.modes(at, cx))),
            )
            .child(self.look_button(ui, cx))
            .child(
                crate::button::reach(div().id("files-editor"))
                    .role(gpui::Role::Button)
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .px_1()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(ui.control))
                    .hover(move |r| r.bg(rgb(ui.hover)))
                    .aria_label(tr("Choose which editor opens files"))
                    .when(self.menu.is_none(), |s| {
                        s.tooltip(tip(format!(
                            "{} · {hint}",
                            tr("Choose which editor opens files")
                        )))
                    })
                    .child(
                        crate::icon!("code-xml", 16.).text_color(rgb(if selected.is_some() {
                            ui.link
                        } else {
                            ui.text
                        })),
                    )
                    .when_some(number, |s, n| s.child(n.to_string()))
                    .child(super::chevron(true, ui.muted))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            v.editors(e.position, cx);
                        }),
                    )
                    .map(Self::by_key(cx, |v, at, _, cx| v.editors(at, cx))),
            )
            .child(
                tool("Create", crate::icon!("plus", 16.), ui)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::root_menu))
                    .map(Self::by_key(cx, |v, at, _, cx| v.entry_menu(None, at, cx))),
            )
            .child(
                tool("Refresh", crate::icon!("rotate-cw", 16.), ui).on_click(cx.listener(
                    |v, _, _, cx| {
                        v.notice = None;
                        v.refresh(cx);
                    },
                )),
            );
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(self.menu_button(bar, ui, cx))
            .children(self.host_row(ui, cx))
            .child(self.navigation_bar(ui, cx))
    }
}

pub(super) fn tool(label: &'static str, icon: gpui::Div, ui: UiColors) -> Stateful<Div> {
    tool_icon(label, icon, ui).tooltip(tip(tr(label)))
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
