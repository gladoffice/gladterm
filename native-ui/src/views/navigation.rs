//! Change folders only after a successful read. Failed requests leave the tree,
//! editor and history untouched so the user can correct the address. Leaving
//! the field restores it.
use super::browser::tool_if;
use super::transfer::{Change, Transfer};
use super::{Follow, Kind, Load, Mode, Open, OpenFile, ReturnFocus, UiColors, Views, msg, tr};
use crate::chat_view::{Draft, TextEdit};
use crate::context_menu::matches_shortcut;
use crate::platform::files;
use crate::tabs::dialog::{Dialog, Outcome, Prompt};
use gpui::{
    App, Context, Div, Entity, KeyDownEvent, Modifiers, MouseButton, Stateful, Subscription, Task,
    Window, div, prelude::*,
};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Visit {
    Manual,
    Chat(usize, usize),
    File,
    History(usize),
    Follow,
    /// Follow another Files pane, which reports its own errors.
    Files,
}

impl Visit {
    fn follows(self) -> bool {
        matches!(self, Self::Follow | Self::Files)
    }
}

struct History {
    paths: Vec<PathBuf>,
    current: usize,
}

impl History {
    fn new(root: &Path) -> Self {
        Self {
            paths: vec![root.into()],
            current: 0,
        }
    }

    fn record(&mut self, root: &Path, visit: Visit) {
        if let Visit::History(i) = visit {
            self.current = i;
            self.paths[i] = root.into();
        } else if self.paths[self.current] != root {
            self.paths.truncate(self.current + 1);
            // The address bar keeps only recent locations, including followed sessions.
            if self.paths.len() == 128 {
                self.paths.remove(0);
            }
            self.current = self.paths.len();
            self.paths.push(root.into());
        }
    }
}

pub(super) fn named_path(parent: &Path, name: &str) -> Result<PathBuf, String> {
    if name.trim().is_empty()
        || matches!(name, "." | "..")
        || name.contains('/')
        || name.contains(char::is_control)
    {
        return Err(tr("Enter a single name without slashes.").into());
    }
    if files::special(name.as_ref()) {
        return Err(tr("Windows does not allow this name. Choose a different one.").into());
    }
    Ok(parent.join(name))
}

fn create_entry(root: &Path, path: &Path, is_dir: bool) -> Result<(), String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| tr("Choose a file inside this folder."))?;
    files::with_project_file(root, relative, |target| {
        if is_dir {
            std::fs::create_dir(target)
        } else {
            std::fs::File::create_new(target).map(drop)
        }
    })
    .map_err(|error| {
        msg(
            "Cannot create {}. Check the name and permissions. {}",
            &[&relative.display(), &error],
        )
    })
}

pub(super) enum Operation {
    Rename,
    Move,
    Trash,
}

pub(super) struct Navigation {
    pub(super) address: Entity<Draft>,
    pub(super) file_address: Entity<Draft>,
    pub(super) recent: Option<Box<super::recent_files::Menu>>,
    pub(super) file_focus: gpui::FocusHandle,
    pub(super) file_error: Option<String>,
    _typing: Subscription,
    history: History,
    pub(super) pending: Option<Task<()>>,
    leaving: Option<Subscription>,
}

impl Navigation {
    pub(super) fn new(root: &Path, cx: &mut Context<Views>) -> Self {
        let mut field = |placeholder, text| {
            cx.new(|cx| {
                let mut field = Draft::pane_field(placeholder, cx).localized();
                field.path = true;
                field.set_text(text, cx);
                field
            })
        };
        let address = field("Folder path", root.display().to_string());
        let file_address = field("File path", String::new());
        // An automatic directory change must not overwrite an unfinished address.
        let typing = cx.observe(&address, |views, field, cx| {
            let field = field.read(cx);
            let (text, composing) = (field.text().to_owned(), field.composing());
            if text == views.root.to_string_lossy() {
                return;
            }
            views.path_typed(&text, cx);
            if views.follow != Follow::Fixed && !composing {
                views.cancel_navigation();
                views.pin_directory(cx);
            }
        });
        Self {
            address,
            file_focus: file_address.read(cx).focus.clone(),
            file_address,
            recent: None,
            file_error: None,
            _typing: typing,
            history: History::new(root),
            pending: None,
            leaving: None,
        }
    }
}

pub(crate) fn resolve(root: &Path, input: &Path) -> Result<PathBuf, String> {
    if input.as_os_str().is_empty() {
        return Err(tr("Enter a folder path.").into());
    }
    if let Ok(rest) = input.strip_prefix("~") {
        let home = std::env::home_dir()
            .ok_or_else(|| tr("Home directory unavailable. Enter an absolute path.").to_owned())?;
        return Ok(home.join(rest));
    }
    Ok(root.join(input))
}

pub(super) struct Folder {
    pub(super) root: PathBuf,
    pub(super) file: Option<PathBuf>,
    repository: bool,
}

/// The path in an address field. Copied text often has spaces or a line break
/// around it. A field that nobody changed keeps a name that ends in a space.
pub(crate) fn typed<'a>(text: &'a str, shown: &str) -> &'a Path {
    Path::new(if text == shown { text } else { text.trim() })
}

pub(super) fn read_folder(path: &Path, visit: Visit) -> std::io::Result<Folder> {
    let mut root = files::canonicalize(path)?;
    let file = root.is_file().then(|| {
        let file = root.clone();
        root.pop();
        file
    });
    // Editor lists no folder, and a file can be readable in one that is not.
    if visit != Visit::File {
        std::fs::read_dir(&root)?;
    }
    Ok(Folder {
        root,
        file,
        repository: false,
    })
}

/// The file as the tree lists it, and the new root if the current one lacks it.
fn locate(root: &Path, file: &Path) -> Result<(Option<PathBuf>, PathBuf), String> {
    let file = files::canonicalize(file)
        .map_err(|e| msg("Cannot preview {}. {}", &[&file.display(), &e]))?;
    if let Ok(base) = files::canonicalize(root)
        && let Ok(relative) = file.strip_prefix(base)
        // The tree lists what is in this folder, not the folder itself.
        && !relative.as_os_str().is_empty()
    {
        return Ok((None, root.join(relative)));
    }
    let folder = file.parent().unwrap_or(&file);
    let root = super::data::git::source::location(folder)
        .map_or_else(|_| folder.to_owned(), |(root, _)| root);
    Ok((Some(root), file))
}

impl Views {
    pub(crate) fn address_composing(&self, cx: &App) -> bool {
        self.nav.address.read(cx).canceling_composition() || self.filter_composing(cx)
    }

    pub(crate) fn address_focused(&self, w: &Window, cx: &App) -> bool {
        self.nav.address.read(cx).focus.is_focused(w)
    }

    pub(super) fn address_focus(&self, cx: &App) -> gpui::FocusHandle {
        self.nav.address.read(cx).focus.clone()
    }

    pub(super) fn address_text<'a>(&self, cx: &'a App) -> &'a str {
        self.nav.address.read(cx).text()
    }

    pub(super) fn focus_address(&self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.address_focus(cx), cx);
        self.nav
            .address
            .update(cx, |field, cx| field.edit(TextEdit::SelectAll, w, cx));
    }

    pub(super) fn file_address(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("editor-address")
            .min_w_0()
            .flex_1()
            .capture_any_mouse_down(cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                if e.button == MouseButton::Left {
                    v.show_recent_files(w, cx);
                }
            }))
            // Leaving an unsubmitted path must not mislabel the active save target.
            .on_mouse_down_out(cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                if v.nav
                    .recent
                    .as_ref()
                    .is_some_and(|m| m.contains(e.position))
                {
                    return;
                }
                v.close_recent_files(cx);
                if !crate::tabs::input_menu::active(w, cx)
                    && v.nav.file_focus.is_focused(w)
                    && v.nav.pending.is_none()
                {
                    v.restore_file_address(cx);
                    cx.notify();
                }
            }))
            .child(self.nav.file_address.clone())
    }

    pub(super) fn restore_file_address(&mut self, cx: &mut Context<Self>) {
        self.nav.recent = None;
        self.nav.file_error = None;
        if self.kind == Kind::Editor {
            self.notice = None;
        }
        let text = self.shown_file();
        self.nav
            .file_address
            .update(cx, |field, cx| field.set_text(text, cx));
    }

    pub(super) fn shown_file(&self) -> String {
        self.file
            .as_deref()
            .map(super::display_path)
            .unwrap_or_default()
    }

    pub(crate) fn editor_composing(&self, cx: &App) -> bool {
        self.nav.file_address.read(cx).canceling_composition()
            || matches!(self.page.as_ref(), Some(Load::Ready(super::Page::Editor(edit))) if edit.composing(cx))
    }

    /// Whether any field of this view has unfinished text of an input method.
    pub(crate) fn composing(&self, cx: &App) -> bool {
        self.address_composing(cx)
            || self.editor_composing(cx)
            || self.message_composing(cx)
            || matches!(self.page.as_ref(), Some(Load::Ready(super::Page::Editor(edit))) if edit.field_composing(cx))
    }

    pub(super) fn file_address_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.files_menu_key(event, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.edit_menu_key(event, w, cx) {
            return;
        }
        let k = &event.keystroke;
        if self.editor_composing(cx) || event.prefer_character_input {
            return;
        }
        if self.nav.file_focus.is_focused(w) && self.recent_file_key(event, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        let field = self.nav.file_address.read(cx);
        if k.key == "f4"
            && (k.modifiers == Modifiers::secondary_key(cx)
                || k.modifiers == (Modifiers::secondary_key(cx) | Modifiers::shift()))
        {
            if !event.is_held {
                self.document_shortcut(k.modifiers.shift, w, cx);
            }
        } else if k.modifiers == Modifiers::secondary_key(cx) && k.key == "l" {
            w.focus(&self.nav.file_focus, cx);
            self.nav
                .file_address
                .update(cx, |field, cx| field.edit(TextEdit::SelectAll, w, cx));
            self.show_recent_files(w, cx);
        } else if field.focus.is_focused(w) && k.modifiers == Modifiers::default() {
            match k.key.as_str() {
                "escape" => {
                    self.cancel_navigation();
                    self.restore_file_address(cx);
                    w.focus(&self.editor_focus, cx);
                }
                "enter" if event.is_held => {}
                "enter" => {
                    let shown = self.shown_file();
                    let path = typed(field.text(), &shown);
                    if path.as_os_str().is_empty() {
                        self.nav.file_error = Some(tr("Enter a file path.").into());
                    } else {
                        // The address replaces some characters of odd names.
                        let same = self.file.clone().filter(|_| field.text() == shown);
                        match same.map_or_else(|| resolve(&self.root, path), Ok) {
                            Ok(path) => self.visit_file(path, w, cx),
                            Err(error) => self.nav.file_error = Some(error),
                        }
                    }
                }
                _ => return,
            }
            cx.notify();
        } else {
            return;
        }
        cx.stop_propagation();
    }

    pub(super) fn start_create(
        &mut self,
        parent: PathBuf,
        is_dir: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = if is_dir {
            tr("New folder")
        } else {
            tr("New file")
        };
        let views = cx.weak_entity();
        // The pane can follow a terminal to another folder in the meantime.
        let root = self.root.clone();
        Dialog::open(
            title,
            super::display_path(&parent),
            Prompt::Input {
                action: tr("Create"),
                label: tr("Name"),
                value: String::new(),
                select: 0,
            },
            w,
            cx,
            move |name, dialog, _, cx| {
                let path = named_path(&parent, &name.unwrap()).map_err(anyhow::Error::msg)?;
                views.update(cx, |_, cx| {
                    let root = root.clone();
                    let job = cx.background_spawn(async move {
                        create_entry(&root, &path, is_dir).map(|_| (root, path))
                    });
                    cx.spawn(async move |this, cx| {
                        let result = job.await;
                        let _ = this.update(cx, |v, cx| {
                            match result {
                                Ok((root, path)) => {
                                    v.notice = None;
                                    if v.root == root {
                                        v.expand(path.parent().unwrap().to_owned(), cx);
                                        if !is_dir {
                                            v.open_file(path, cx);
                                        }
                                    } else if !is_dir {
                                        cx.emit(OpenFile {
                                            root,
                                            path,
                                            how: Open::Go,
                                            location: None,
                                        });
                                    }
                                    Dialog::finish(dialog, Ok(()), cx);
                                }
                                Err(error) => Dialog::finish(dialog, Err(error), cx),
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                })?;
                Ok(Outcome::Pending)
            },
        );
    }

    pub(super) fn ask_change(
        &mut self,
        selection: super::multi::Batch,
        operation: Operation,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = super::multi::roots(&selection);
        if !self.can_change(&entries, matches!(operation, Operation::Rename), cx) {
            return;
        }
        let item = &entries[0];
        let subject = if entries.len() == 1 {
            super::display_path(&item.path)
        } else {
            let names = entries
                .iter()
                .take(3)
                .map(|e| super::display_path(e.path.strip_prefix(&self.root).unwrap_or(&e.path)))
                .collect::<Vec<_>>();
            format!(
                "{} · {}{}",
                msg("{} selected", &[&entries.len()]),
                names.join(", "),
                if entries.len() > names.len() {
                    "…"
                } else {
                    ""
                }
            )
        };
        let (title, prompt) = match operation {
            Operation::Rename => {
                let name = item
                    .path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                let select = if item.is_dir {
                    name.len()
                } else {
                    Path::new(&name).file_stem().unwrap().len()
                };
                (
                    tr("Rename"),
                    Prompt::Input {
                        action: tr("Rename"),
                        label: tr("Name"),
                        value: name,
                        select,
                    },
                )
            }
            Operation::Move => {
                let value = item.path.parent().unwrap().display().to_string();
                (
                    tr("Move to…"),
                    Prompt::Input {
                        action: tr("Move"),
                        label: tr("Destination folder"),
                        select: value.len(),
                        value,
                    },
                )
            }
            Operation::Trash => (
                tr("Move to Trash"),
                Prompt::Confirm {
                    action: tr("Move to Trash"),
                    warning: super::transfer::standard_warning(&entries),
                },
            ),
        };
        let views = cx.weak_entity();
        let root = self.root.clone();
        Dialog::open(
            title,
            subject,
            prompt,
            w,
            cx,
            move |input, dialog, w, cx| {
                let item = &entries[0];
                let change = match operation {
                    Operation::Rename => {
                        let input = input.unwrap();
                        // The field cannot show every name exactly. Nobody changed this one.
                        if *input == *item.path.file_name().unwrap().to_string_lossy() {
                            return Ok(Outcome::Done);
                        }
                        let path = named_path(item.path.parent().unwrap(), &input);
                        Change::Rename(path.map_err(anyhow::Error::msg)?)
                    }
                    Operation::Move => Change::Transfer(
                        Transfer::Move,
                        resolve(&root, Path::new(&input.unwrap())).map_err(anyhow::Error::msg)?,
                    ),
                    Operation::Trash => Change::Trash,
                };
                views.update(cx, |v, cx| {
                    anyhow::ensure!(!v.updating(), tr("Updating files…"));
                    // The name or the folder was typed. Only a standard folder
                    // needs another question.
                    if !matches!(change, Change::Trash)
                        && let Some(warning) = super::transfer::standard_warning(&entries)
                    {
                        v.confirm_first(entries.clone(), change, true, Some(warning), w, cx);
                        return Ok(Outcome::Done);
                    }
                    v.confirm_change(entries.clone(), change, dialog, cx)
                })?
            },
        );
    }

    fn cancel_address(&mut self, cx: &mut Context<Self>) {
        self.cancel_navigation();
        self.notice = None;
        self.restore_address(cx);
        cx.notify();
    }

    pub(super) fn relocate_root(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let editing = self.nav.address.read(cx).text() != self.root.to_string_lossy();
        self.nav.history.paths[self.nav.history.current] = root.clone();
        self.root = root;
        if !editing {
            self.restore_address(cx);
        }
    }

    pub(super) fn restore_address(&mut self, cx: &mut Context<Self>) {
        self.nav.address.update(cx, |field, cx| {
            field.set_text(self.root.display().to_string(), cx)
        });
    }

    /// Name the folder that is shown again, before a command acts on it. After a
    /// failed request the field still holds the other path.
    pub(super) fn drop_typed_address(&mut self, cx: &mut Context<Self>) {
        let field = self.nav.address.read(cx);
        if self.nav.pending.is_none()
            && !field.composing()
            && field.text() != self.root.to_string_lossy()
        {
            self.restore_address(cx);
        }
    }

    pub(super) fn cancel_navigation(&mut self) {
        self.nav.pending = None;
    }

    /// Select a file in the tree without opening it. The folder and what it
    /// follows change only if the file is somewhere else.
    pub(crate) fn show_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.notice = None;
        let root = self.root.clone();
        let previous = self.nav.address.read(cx).text().to_owned();
        let job = cx.background_spawn(async move { locate(&root, &path) });
        self.nav.pending = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.cancel_navigation();
                // Somebody types an address or a filter meanwhile.
                if v.address_composing(cx) || v.nav.address.read(cx).text() != previous {
                    cx.notify();
                    return;
                }
                match result {
                    Ok((root, path)) => {
                        // Icons show one folder at a time.
                        let folder = path.parent().filter(|_| v.look.mode == Mode::Icons);
                        let root = folder.map(Path::to_owned).or(root);
                        if let Some(root) = root.filter(|root| *root != v.root) {
                            v.set_folder(root, Visit::Manual, cx);
                        }
                        v.multi.clear();
                        // The filter could hide the file.
                        v.filter = None;
                        // Nothing lists the top of a file system.
                        if path == v.root {
                            v.selection = None;
                            cx.notify();
                            return;
                        }
                        for dir in path.ancestors().skip(1) {
                            if !dir.starts_with(&v.root) {
                                break;
                            }
                            v.expand(dir.to_owned(), cx);
                        }
                        v.selection = Some(path);
                        v.revealing = true;
                        v.finish_reveal();
                    }
                    Err(error) => v.notice = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn can_reveal_path(&self, cx: &App) -> bool {
        self.follow == Follow::Fixed
            && !self.busy()
            && !self.address_composing(cx)
            && self.nav.address.read(cx).text() == self.root.to_string_lossy()
    }

    pub(crate) fn reveal_path(
        &mut self,
        path: PathBuf,
        line: usize,
        column: usize,
        cx: &mut Context<Self>,
    ) {
        self.visit_folder(path, Visit::Chat(line, column), cx);
    }

    pub(crate) fn navigate(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.visit_folder(path, Visit::Manual, cx);
    }

    pub(super) fn follow_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.kind == Kind::Git || path != self.root {
            self.visit_folder(path, Visit::Follow, cx);
        }
    }

    /// Show the folder of a Files pane. If it is gone, this pane keeps its own.
    pub(crate) fn follow_files(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.cancel_navigation();
        self.visit_folder(path, Visit::Files, cx);
    }

    /// Open the file of the address. Whoever leaves the field meanwhile keeps the
    /// keyboard where it is.
    pub(super) fn visit_file(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        self.visit_folder(path, Visit::File, cx);
        w.focus(&self.nav.file_focus, cx);
        self.nav.leaving = Some(cx.on_blur(&self.nav.file_focus, w, |v, w, cx| {
            if w.is_window_active() && v.nav.pending.is_some() {
                v.cancel_navigation();
                v.restore_file_address(cx);
                cx.notify();
            }
        }));
    }

    fn visit_folder(&mut self, path: PathBuf, visit: Visit, cx: &mut Context<Self>) {
        if !visit.follows() {
            self.line._task = None;
        }
        let field = if visit == Visit::File {
            self.nav.file_error = None;
            self.nav.file_address.clone()
        } else {
            self.notice = None;
            self.nav.address.clone()
        };
        let previous = field.read(cx).text().to_owned();
        let git = self.kind == Kind::Git;
        let job = cx.background_spawn(async move {
            let mut folder = read_folder(&path, visit).map_err(|error| {
                let reason = if visit == Visit::File {
                    "Cannot preview {}. {}"
                } else {
                    "Cannot list {}. {}"
                };
                msg(reason, &[&path.display(), &error])
            })?;
            if git {
                folder.file = None;
                if let Ok((root, _)) = super::data::git::source::location(&folder.root) {
                    folder.root = root;
                    folder.repository = true;
                }
            }
            Ok::<_, String>(folder)
        });
        self.nav.pending = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.cancel_navigation();
                let address = field.read(cx);
                if address.canceling_composition() || address.text() != previous {
                    return;
                }
                match result {
                    Ok(folder) if visit == Visit::File && folder.file.is_none() => {
                        v.nav.file_error = Some(tr("Choose a regular file.").into());
                    }
                    Ok(folder) => v.show_folder(folder, visit, cx),
                    Err(error) if visit == Visit::File => v.nav.file_error = Some(error),
                    // The address still names the folder that this pane shows.
                    Err(_) if visit == Visit::Files => {}
                    Err(error) => v.notice = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn show_folder(&mut self, folder: Folder, visit: Visit, cx: &mut Context<Self>) {
        if self.kind == Kind::Git {
            if !visit.follows() {
                self.pin_directory(cx);
            }
            self.select_repository(folder.root.clone(), cx);
            // Unfinished work can keep the old repository.
            if self.root == folder.root && (folder.repository || !visit.follows()) {
                super::project::remember(&folder.root, cx);
            }
            self.restore_address(cx);
            return;
        }
        if let Visit::Chat(line, column) = visit {
            self.selection = None;
            if let Some(path) = &folder.file
                && let Some(index) = self.tree.iter().position(|(_, row)| row.path == *path)
            {
                self.scroll_to(index, gpui::ScrollStrategy::Nearest);
                self.request_file(
                    path.clone(),
                    Open::Go,
                    Some((line, super::data::Column::Bytes(column))),
                    cx,
                );
                return;
            }
        }
        self.set_folder(folder.root, visit, cx);
        if self.visible && self.kind == Kind::Files {
            self.expand(self.root.clone(), cx);
        }
        if let Some(path) = folder.file {
            if let Visit::Chat(line, column) = visit {
                self.request_file(
                    path,
                    Open::Go,
                    Some((line, super::data::Column::Bytes(column))),
                    cx,
                );
            } else {
                self.open_file(path, cx);
            }
        } else {
            self.load_visible(cx);
        }
    }

    fn set_folder(&mut self, root: PathBuf, visit: Visit, cx: &mut Context<Self>) {
        if !visit.follows() {
            self.pin_directory(cx);
            self.close_folders(cx);
            if self.kind == Kind::Files {
                super::project::remember(&root, cx);
            }
        }
        self.menu = None;
        self.nav.history.record(&root, visit);
        if self.root != root {
            self.root = root;
            self.selection = None;
            self.filter = None;
            self.restore_file_address(cx);
        }
        self.restore_address(cx);
        self.clear_dirs();
    }

    fn address_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let field = self.nav.address.read(cx);
        if field.canceling_composition() {
            return;
        }
        let key = k.key.as_str();
        if k.modifiers == Modifiers::secondary_key(cx) && key == "l" {
            self.open_folders(w, cx);
        } else if self.kind == Kind::Files
            && let Some((_, direction)) = [
                ("Alt+Left", "left"),
                ("Alt+Right", "right"),
                ("Alt+Up", "up"),
            ]
            .into_iter()
            .find(|(keys, _)| matches_shortcut(e, keys))
        {
            self.step(direction, cx);
        } else if k.modifiers == Modifiers::default() && key == "escape" {
            // The key that closed the menu can still be held.
            if !e.is_held {
                self.cancel_address(cx);
                cx.emit(ReturnFocus);
            }
        } else if k.modifiers == Modifiers::default() && key == "enter" {
            if !e.is_held {
                let path = typed(field.text(), &self.root.to_string_lossy());
                match resolve(&self.root, path) {
                    Ok(path) => self.navigate(path, cx),
                    Err(error) => {
                        self.notice = Some(error);
                        cx.notify();
                    }
                }
            }
        } else {
            return;
        }
        cx.stop_propagation();
    }

    pub(super) fn step(&mut self, direction: &str, cx: &mut Context<Self>) {
        let history = &self.nav.history;
        if direction == "up" {
            if let Some(parent) = self.root.parent() {
                self.navigate(parent.to_owned(), cx);
            }
        } else {
            let index = if direction == "left" {
                history.current.checked_sub(1)
            } else {
                Some(history.current + 1)
            };
            if let Some(i) = index
                && let Some(path) = history.paths.get(i)
            {
                self.visit_folder(path.clone(), Visit::History(i), cx);
            }
        }
    }

    pub(super) fn history_buttons(&self, ui: UiColors, cx: &Context<Self>) -> [Stateful<Div>; 3] {
        let history = &self.nav.history;
        [
            (
                "left",
                "Back",
                crate::icon!("arrow-left", 16.),
                history.current > 0,
            ),
            (
                "right",
                "Forward",
                crate::icon!("arrow-right", 16.),
                history.current + 1 < history.paths.len(),
            ),
            (
                "up",
                "Parent folder",
                crate::icon!("arrow-up", 16.),
                self.root.parent().is_some(),
            ),
        ]
        .map(|(step, label, icon, enabled)| {
            tool_if(enabled, label, icon, ui, cx, move |v, cx| v.step(step, cx))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        })
    }

    pub(super) fn folder_field(&self, cx: &Context<Self>) -> Div {
        div()
            .min_w_0()
            .flex_1()
            .capture_key_down(cx.listener(Self::address_key))
            // Before the field takes the keyboard.
            .capture_any_mouse_down(cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                if e.button == MouseButton::Left {
                    v.show_folders(crate::button::keyboard(w, cx), cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|v, _, w, cx| {
                if !crate::tabs::input_menu::active(w, cx) {
                    v.drop_typed_address(cx);
                }
            }))
            .child(self.nav.address.clone())
    }

    pub(super) fn navigation_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let address = self
            .folder_field(cx)
            .id("files-address")
            .map(|r| Self::drop_folder(r, self.root.clone(), ui, cx));
        self.path_row(self.with_bookmark(address, cx), ui, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creating_an_entry_rejects_replaced_folders_and_existing_links() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let root = project.path();
        let parent = root.join("src");
        crate::platform::files::symlink(outside.path(), &parent).unwrap();
        for is_dir in [true, false] {
            assert!(create_entry(root, &parent.join("new"), is_dir).is_err());
            assert!(create_entry(root, &parent, is_dir).is_err());
        }
        assert!(parent.is_symlink());
        assert!(!outside.path().join("new").exists());
    }

    #[test]
    fn address_accepts_home_relative_and_absolute_paths() {
        let root = Path::new("/work");
        assert_eq!(
            resolve(root, Path::new("~/src")).unwrap(),
            std::env::home_dir().unwrap().join("src")
        );
        assert_eq!(
            resolve(root, Path::new("~")).unwrap(),
            std::env::home_dir().unwrap()
        );
        assert_eq!(
            resolve(root, Path::new("~backup")).unwrap(),
            root.join("~backup")
        );
        #[cfg(windows)]
        assert_eq!(
            resolve(root, Path::new("~\\src")).unwrap(),
            std::env::home_dir().unwrap().join("src")
        );
        assert_eq!(resolve(root, Path::new("/tmp")).unwrap(), Path::new("/tmp"));
        assert!(resolve(root, Path::new("")).is_err());
    }

    #[test]
    fn spaces_around_a_typed_path_are_ignored() {
        assert_eq!(typed(" ~/my src\n", "/work"), Path::new("~/my src"));
        assert_eq!(typed(" \t", "/work"), Path::new(""));
        assert_eq!(typed("/work ", "/work "), Path::new("/work "));
    }

    #[test]
    fn entering_a_file_opens_its_parent_and_branches_history() {
        let dir = tempfile::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let path = root.join("子目录");
        std::fs::create_dir(&path).unwrap();
        let file = path.join("a b.rs");
        std::fs::write(&file, "fn main() {}").unwrap();
        let folder = read_folder(&file, Visit::Manual).unwrap();
        assert_eq!(folder.file, Some(file.clone()));
        assert_eq!(folder.root, path);
        let mut history = History::new(&root);
        history.record(&folder.root, Visit::Manual);
        assert!(read_folder(&root.join("missing"), Visit::Manual).is_err());
        assert_eq!(history.paths[history.current], path);
        history.record(&root, Visit::History(0));
        history.record(Path::new("/"), Visit::Manual);
        assert_eq!(history.paths, [root, PathBuf::from("/")]);
    }

    #[test]
    fn the_shown_folder_is_found_in_the_one_above() {
        let dir = tempfile::tempdir().unwrap();
        let above = files::canonicalize(dir.path()).unwrap();
        let folder = above.join("docs");
        let file = folder.join("a.md");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&file, "").unwrap();
        assert_eq!(locate(&folder, &file).unwrap(), (None, file));
        let found = locate(&folder, &folder).unwrap();
        assert_eq!(found, (Some(above), folder));
    }

    // Before macOS 13 this needs the right to list the folder.
    #[cfg(unix)]
    #[test]
    fn a_file_opens_from_a_folder_that_cannot_be_listed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let folder = files::canonicalize(dir.path()).unwrap().join("closed");
        std::fs::create_dir(&folder).unwrap();
        let file = folder.join("known.txt");
        std::fs::write(&file, "").unwrap();
        let allow = |mode| {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        allow(0o311);
        let listed = std::fs::read_dir(&folder).is_ok();
        let found = read_folder(&file, Visit::File);
        let loaded =
            super::super::data::load_view(&folder, Some(file.as_path()), super::super::View::Code);
        allow(0o755);
        if listed {
            return; // An administrator may list everything.
        }
        assert!(loaded.is_ok());
        assert_eq!(found.unwrap().file, Some(file));
    }
}
