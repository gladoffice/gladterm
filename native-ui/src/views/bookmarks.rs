//! Folders and files that the user keeps at hand, in the order of the user. One
//! private file holds both lists for all windows. Drawing uses the copy in memory.
use super::{
    Kind, Views, data::Entry, display_path, filename, msg, project::short_path, recent_files::has,
    tip, tr, transfer::Relocation, transfer::relocated,
};
use crate::{
    context_menu::Actions,
    platform::files,
    tabs::dialog::{Dialog, Outcome, Prompt},
    theme::Theme,
};
use gpui::{App, Context, Div, Global, MouseButton, Task, Window, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
};

const NAME: &str = "bookmarks.json";
/// In each list.
const MOST: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum List {
    Folders,
    Files,
}

impl List {
    fn of(is_dir: bool) -> Self {
        if is_dir { Self::Folders } else { Self::Files }
    }
}

#[derive(Clone)]
pub(crate) enum Edit {
    Add,
    Remove,
    Up,
    Down,
    /// In a menu this holds the old name and asks for the new one. Without a
    /// name the bookmark has that of its target.
    Rename(Option<String>),
}

impl Edit {
    pub(crate) fn asks(&self) -> bool {
        matches!(self, Self::Rename(_))
    }
}

// An unknown field comes from a newer version, which would lose it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bookmark {
    path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lists {
    folders: Vec<Bookmark>,
    files: Vec<Bookmark>,
}

impl Lists {
    fn get(&self, list: List) -> &Vec<Bookmark> {
        match list {
            List::Folders => &self.folders,
            List::Files => &self.files,
        }
    }

    fn has(&self, list: List, path: &Path) -> bool {
        self.get(list).iter().any(|mark| mark.path == path)
    }

    fn edit(&mut self, list: List, path: PathBuf, edit: Edit) {
        let marks = match list {
            List::Folders => &mut self.folders,
            List::Files => &mut self.files,
        };
        // Another window can have changed the list since this one drew it.
        match (edit, marks.iter().position(|mark| mark.path == path)) {
            (Edit::Add, None) => marks.push(Bookmark { path, name: None }),
            (Edit::Remove, Some(i)) => {
                marks.remove(i);
            }
            (Edit::Up, Some(i)) if i > 0 => marks.swap(i, i - 1),
            (Edit::Down, Some(i)) if i + 1 < marks.len() => marks.swap(i, i + 1),
            (Edit::Rename(name), Some(i)) => marks[i].name = name,
            _ => {}
        }
    }

    fn follow(&mut self, from: &Path, to: &Path) {
        for marks in [&mut self.folders, &mut self.files] {
            for mark in marks.iter_mut() {
                let new = relocated(&mark.path, (from, Some(to)));
                // JSON cannot hold a name that is not UTF-8.
                if let Some(new) = new.filter(|path| path.to_str().is_some()) {
                    mark.path = new;
                }
            }
            // The target can have had a bookmark before.
            let mut seen = HashSet::new();
            marks.retain(|mark| seen.insert(mark.path.clone()));
        }
    }

    /// Whether every version can read this again.
    fn check(&self) -> io::Result<()> {
        let mut marks = self.folders.iter().chain(&self.files);
        if !marks.all(|mark| mark.path.is_absolute()) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let size = serde_json::to_vec(self)?.len() as u64;
        if self.folders.len().max(self.files.len()) > MOST || size > files::STATE_SIZE {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(())
    }

    /// The targets that are not there. As with recent files, don't ask an
    /// unavailable server.
    fn missing(&self) -> HashSet<PathBuf> {
        let mounts = files::mount_points();
        let missing = |path: &Path, there: fn(&Path) -> bool| {
            (!files::on_slow_mount(&mounts, path) && !there(path)).then(|| path.to_owned())
        };
        let folders = self.folders.iter().map(|mark| (mark, Path::is_dir as _));
        let files = self.files.iter().map(|mark| (mark, Path::is_file as _));
        folders
            .chain(files)
            .filter_map(|(mark, there)| missing(&mark.path, there))
            .collect()
    }
}

/// A file that is damaged or from a newer version is an error and stays.
fn read(file: &Path) -> io::Result<Lists> {
    let lists: Lists = files::read_state(file)?;
    lists.check()?;
    Ok(lists)
}

fn change(file: &Path, edit: impl FnOnce(&mut Lists)) -> io::Result<Lists> {
    let _turn = files::lock_state(file)?;
    let old = read(file)?;
    let mut new = old.clone();
    edit(&mut new);
    if new != old {
        new.check()?;
        files::write_state(file, &new)?;
    }
    Ok(new)
}

/// What the file held when this process last read it.
#[derive(Default)]
pub(crate) struct Bookmarks {
    lists: Lists,
    missing: HashSet<PathBuf>,
}
impl Global for Bookmarks {}

/// Read or change the file after earlier calls, then show its contents in all
/// windows.
fn update(
    work: impl FnOnce(&Path) -> io::Result<Lists> + Send + 'static,
    cx: &App,
) -> Task<Result<(), String>> {
    let done = files::after_others(move || {
        let file = files::state_dir().map_err(|e| e.to_string())?.join(NAME);
        work(&file).map_err(|e| msg("Cannot save {}. {}", &[&display_path(&file), &e]))
    });
    cx.spawn(async move |cx| {
        let lists = done.await.map_err(|e| e.to_string())??;
        cx.update(|cx| {
            show(lists.clone(), None, cx);
            let look = cx.background_spawn(async move { (lists.missing(), lists) });
            cx.spawn(async move |cx| {
                let (missing, lists) = look.await;
                cx.update(|cx| {
                    // A newer change looks for its own targets.
                    let shown = cx.try_global::<Bookmarks>();
                    if shown.is_some_and(|shown| shown.lists == lists) {
                        show(lists, Some(missing), cx);
                    }
                });
            })
            .detach();
        });
        Ok(())
    })
}

/// Tell the views only about a difference.
fn show(lists: Lists, missing: Option<HashSet<PathBuf>>, cx: &mut App) {
    let (same, before) = match cx.try_global::<Bookmarks>() {
        Some(shown) => (shown.lists == lists, shown.missing.clone()),
        None => (false, HashSet::new()),
    };
    let missing = missing.unwrap_or_else(|| before.clone());
    if !same || missing != before {
        cx.set_global(Bookmarks { lists, missing });
    }
}

fn log(done: Task<Result<(), String>>, cx: &App) {
    cx.spawn(async move |_| {
        if let Err(error) = done.await {
            eprintln!("{error}");
        }
    })
    .detach();
}

/// Another process can have changed the file.
pub(crate) fn refresh(cx: &App) {
    log(update(read, cx), cx);
}

/// Bookmarks go along with what moves. Those of deleted items stay.
pub(super) fn relocate(moves: &[Relocation<'_>], cx: &App) {
    let moves: Vec<_> = moves
        .iter()
        .filter_map(|&(from, to)| Some((from.to_owned(), to?.to_owned())))
        .collect();
    if !moves.is_empty() {
        let follow = move |lists: &mut Lists| {
            for (from, to) in &moves {
                lists.follow(from, to);
            }
        };
        log(update(move |file| change(file, follow), cx), cx);
    }
}

/// The list that has a bookmark of this path.
pub(crate) fn find(path: &Path, cx: &App) -> Option<List> {
    let lists = &cx.try_global::<Bookmarks>()?.lists;
    [List::Folders, List::Files]
        .into_iter()
        .find(|list| lists.has(*list, path))
}

pub(super) fn label(marked: bool) -> &'static str {
    if marked {
        tr("Remove bookmark")
    } else {
        tr("Add bookmark")
    }
}

/// The rows on top of a menu, below their title. `query` is in small letters.
pub(super) fn rows<C: Clone + 'static>(
    list: List,
    query: &str,
    open: fn(PathBuf) -> C,
    edit: fn(PathBuf, Edit) -> C,
    cx: &App,
) -> Actions<C> {
    let mut rows = Actions::wide(Default::default());
    let Some(shown) = cx.try_global::<Bookmarks>() else {
        return rows;
    };
    let home = std::env::home_dir();
    let home = home.as_deref();
    let marks = shown.lists.get(list);
    for (i, Bookmark { path, name }) in marks.iter().enumerate() {
        let named = name
            .as_ref()
            .is_some_and(|name| name.to_lowercase().contains(query));
        if !named && !has(path, query, home) {
            continue;
        }
        if rows.is_empty() {
            rows.push(tr("Bookmarks"), "", None);
        }
        let mut more = Actions::new(Default::default(), vec![]);
        for (label, command) in [
            (tr("Rename…"), Some(Edit::Rename(name.clone()))),
            (tr("Move up"), (i > 0).then_some(Edit::Up)),
            (tr("Move down"), (i + 1 < marks.len()).then_some(Edit::Down)),
            (tr("Remove"), Some(Edit::Remove)),
        ] {
            more.push(
                label,
                "",
                command.map(|command| edit(path.clone(), command)),
            );
        }
        // A name of the user does not tell the one of the target.
        let (label, place) = match name {
            Some(name) => (display_path(Path::new(name)), Some(path.as_path())),
            None => (filename(path), path.parent()),
        };
        let place = place.map(|place| short_path(place, home));
        let gone = shown.missing.contains(path);
        let full = [
            Some(label.as_str()),
            place.as_deref(),
            gone.then(|| tr("Missing")),
        ];
        let full = full.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let row = rows.push(label, "", Some(open(path.clone())));
        row.full = Some(full.into());
        row.path = place.map(Into::into);
        row.gone = gone;
        row.submenu = Some(Box::new(more));
    }
    rows
}

/// Change a bookmark, after a question for a new name. `report` gets an error.
pub(crate) fn edit<T: 'static>(
    list: List,
    path: PathBuf,
    edit: Edit,
    report: fn(&mut T, String),
    w: &Window,
    cx: &mut Context<T>,
) {
    if let Edit::Rename(name) = edit {
        return ask_name(list, path, name, w, cx);
    }
    apply(list, path, edit, report, cx);
}

fn apply<T: 'static>(
    list: List,
    path: PathBuf,
    edit: Edit,
    report: fn(&mut T, String),
    cx: &mut Context<T>,
) {
    let edit = move |lists: &mut Lists| lists.edit(list, path, edit);
    let done = update(move |file| change(file, edit), cx);
    cx.spawn(async move |this, cx| {
        if let Err(error) = done.await {
            let _ = this.update(cx, |view, cx| {
                report(view, error);
                cx.notify();
            });
        }
    })
    .detach();
}

fn ask_name(list: List, path: PathBuf, name: Option<String>, w: &Window, cx: &mut App) {
    let value = name.unwrap_or_else(|| filename(&path));
    Dialog::open(
        tr("Rename"),
        display_path(&path),
        Prompt::Input {
            action: tr("Rename"),
            label: tr("Name"),
            select: value.len(),
            value,
        },
        w,
        cx,
        move |name, dialog, _, cx| {
            let name = name.map(|name| name.trim().to_owned());
            let name = name.filter(|name| !name.is_empty() && *name != filename(&path));
            let path = path.clone();
            let edit = move |lists: &mut Lists| lists.edit(list, path, Edit::Rename(name));
            let done = update(move |file| change(file, edit), cx);
            cx.spawn(async move |cx| {
                let result = done.await;
                cx.update(|cx| Dialog::finish(dialog, result, cx));
            })
            .detach();
            Ok(Outcome::Pending)
        },
    );
}

/// The address field and its button, which hovering over either one shows.
const ADDRESS: &str = "address";

impl Views {
    /// What the address names.
    fn bookmark_target(&self) -> Option<(List, &Path)> {
        match self.kind {
            Kind::Files => Some((List::Folders, &self.root)),
            Kind::Editor => Some((List::Files, self.file.as_deref()?)),
            Kind::Git => None,
        }
    }

    fn bookmark_failed(&mut self, error: String) {
        if self.kind == Kind::Editor {
            self.nav.file_error = Some(error);
        } else {
            self.notice = Some(error);
        }
    }

    pub(super) fn edit_bookmark(
        &mut self,
        list: List,
        path: PathBuf,
        change: Edit,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        edit(list, path, change, Self::bookmark_failed, w, cx);
    }

    /// Returns false for a document without a file.
    pub(crate) fn toggle_bookmark(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((list, path)) = self.bookmark_target() else {
            return false;
        };
        let edit = match find(path, cx) {
            Some(_) => Edit::Remove,
            None => Edit::Add,
        };
        let path = path.to_owned();
        apply(list, path, edit, Self::bookmark_failed, cx);
        true
    }

    pub(super) fn toggle_entry_bookmark(&mut self, item: Entry, cx: &mut Context<Self>) {
        let (path, link) = (item.path, item.link);
        if let Some(list) = find(&path, cx) {
            return apply(list, path, Edit::Remove, Self::bookmark_failed, cx);
        }
        if !link {
            let list = List::of(item.is_dir);
            return apply(list, path, Edit::Add, Self::bookmark_failed, cx);
        }
        let target = path.clone();
        let look = cx.background_spawn(async move { List::of(target.is_dir()) });
        cx.spawn(async move |this, cx| {
            let list = look.await;
            let _ = this.update(cx, |_, cx| {
                apply(list, path, Edit::Add, Self::bookmark_failed, cx);
            });
        })
        .detach();
    }

    /// Put the button into the end of an address field. In a narrow pane the
    /// text has the room until the pointer comes or there is a bookmark.
    pub(super) fn with_bookmark(&self, field: impl IntoElement, cx: &Context<Self>) -> Div {
        let row = div().relative().flex().flex_1().min_w_0().group(ADDRESS);
        let draft = match self.kind {
            Kind::Editor => &self.nav.file_address,
            _ => &self.nav.address,
        };
        let Some((_, path)) = self.bookmark_target() else {
            draft.read(cx).button_room.set(false);
            return row.child(field);
        };
        let marked = find(path, cx).is_some();
        // The keyboard has to see where it is.
        let hidden = !marked && self.bar_width() < px(432.) && !crate::button::reaching();
        draft.read(cx).button_room.set(!hidden);
        let theme = Theme::get(cx);
        let ui = theme.ui_on(theme.input);
        let label = label(marked);
        let (icon, color) = if marked {
            (crate::icon!(own "bookmark-fill", 14.), ui.link)
        } else {
            (crate::icon!("bookmark", 14.), ui.muted)
        };
        let button = crate::button::button("bookmark", label)
            .flex()
            .items_center()
            .justify_center()
            .size(px(22.))
            .rounded_md()
            .bg(rgb(theme.input.0))
            .text_color(rgb(color))
            // The field below must not open its list. Then only the button itself
            // knows that the pointer is there.
            .occlude()
            .hover(move |s| s.bg(rgb(ui.hover)).opacity(1.))
            .when(hidden, |s| {
                s.opacity(0.).group_hover(ADDRESS, |s| s.opacity(1.))
            })
            .tooltip(tip(label))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(|v, _, _, cx| {
                v.toggle_bookmark(cx);
            }))
            .child(icon);
        row.child(field).child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(px(4.))
                .flex()
                .items_center()
                .child(button),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn paths(marks: &[Bookmark]) -> Vec<&Path> {
        marks.iter().map(|mark| mark.path.as_path()).collect()
    }

    fn edit(file: &Path, list: List, path: &Path, edit: Edit) -> io::Result<Lists> {
        change(file, |lists| lists.edit(list, path.to_owned(), edit))
    }

    #[test]
    fn the_user_orders_and_names_each_list() {
        let temp = files::tempdir().unwrap();
        let file = temp.path().join("new/bookmarks.json");
        let [a, b, c] = ["a", "b", "c"].map(|name| temp.path().join(name));
        for path in [&a, &b, &c, &a] {
            edit(&file, List::Folders, path, Edit::Add).unwrap();
        }
        edit(&file, List::Files, &a, Edit::Add).unwrap();
        edit(&file, List::Folders, &a, Edit::Up).unwrap();
        edit(&file, List::Folders, &c, Edit::Down).unwrap();
        edit(&file, List::Folders, &c, Edit::Up).unwrap();
        edit(&file, List::Folders, &a, Edit::Down).unwrap();
        edit(&file, List::Folders, &b, Edit::Remove).unwrap();
        edit(&file, List::Folders, &b, Edit::Rename(Some("gone".into()))).unwrap();
        edit(&file, List::Folders, &a, Edit::Rename(Some("Work".into()))).unwrap();
        let lists = read(&file).unwrap();
        assert_eq!(paths(&lists.folders), [&c, &a]);
        assert_eq!(lists.folders[1].name.as_deref(), Some("Work"));
        assert_eq!(paths(&lists.files), [&a]);
        assert_eq!(lists.files[0].name, None);
    }

    #[test]
    fn two_writers_keep_the_bookmarks_of_each_other() {
        let temp = files::tempdir().unwrap();
        let file = temp.path().join(NAME);
        std::thread::scope(|scope| {
            for writer in ["a", "b"] {
                let (file, root) = (&file, temp.path());
                scope.spawn(move || {
                    for i in 0..25 {
                        let path = root.join(format!("{writer}{i}"));
                        edit(file, List::Files, &path, Edit::Add).unwrap();
                    }
                });
            }
        });
        assert_eq!(read(&file).unwrap().files.len(), 50);
    }

    #[test]
    fn a_file_that_is_not_understood_stays() {
        let temp = files::tempdir().unwrap();
        let file = temp.path().join(NAME);
        let path = temp.path().join("a");
        let long = " ".repeat(files::STATE_SIZE as usize) + r#"{"folders":[],"files":[]}"#;
        for text in [
            "damaged",
            "",
            r#"{"folders":[],"files":[],"groups":[]}"#,
            r#"{"folders":[{"path":"relative"}],"files":[]}"#,
            &long,
        ] {
            fs::write(&file, text).unwrap();
            assert!(edit(&file, List::Files, &path, Edit::Add).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
        }
        assert!(read(temp.path()).is_err());
    }

    #[test]
    fn a_full_list_refuses_another_bookmark() {
        let temp = files::tempdir().unwrap();
        let file = temp.path().join(NAME);
        let add = |i: usize| {
            let path = temp.path().join(i.to_string());
            edit(&file, List::Folders, &path, Edit::Add)
        };
        for i in 0..MOST {
            add(i).unwrap();
        }
        assert_eq!(add(MOST).unwrap_err().kind(), io::ErrorKind::FileTooLarge);
        assert_eq!(read(&file).unwrap().folders.len(), MOST);
        let name = "x".repeat(files::STATE_SIZE as usize);
        let first = temp.path().join("0");
        assert!(edit(&file, List::Folders, &first, Edit::Rename(Some(name))).is_err());
        assert_eq!(read(&file).unwrap().folders[0].name, None);
    }

    #[test]
    fn moved_targets_keep_their_place_and_name() {
        let root = std::env::temp_dir();
        let mark = |name: &str| Bookmark {
            path: root.join(name),
            name: Some(name.into()),
        };
        let mut lists = Lists {
            folders: vec![mark("old"), mark("other"), mark("old/sub")],
            files: vec![mark("old/a"), mark("older"), mark("new/a")],
        };
        lists.follow(&root.join("old"), &root.join("new"));
        let root = root.as_path();
        let folders = ["new", "other", "new/sub"].map(|name| root.join(name));
        assert_eq!(paths(&lists.folders), folders);
        assert_eq!(lists.folders[0].name.as_deref(), Some("old"));
        // Both bookmarks lead to the same file now.
        assert_eq!(
            paths(&lists.files),
            [root.join("new/a"), root.join("older")]
        );
    }

    #[test]
    fn missing_targets_are_found_and_kept() {
        let temp = files::tempdir().unwrap();
        let root = temp.path();
        let (file, folder) = (root.join("file"), root.join("folder"));
        fs::write(&file, "").unwrap();
        fs::create_dir(&folder).unwrap();
        let mark = |path: &Path| Bookmark {
            path: path.to_owned(),
            name: None,
        };
        let lists = Lists {
            folders: vec![mark(&folder), mark(&file), mark(&root.join("a"))],
            files: vec![mark(&file), mark(&root.join("b"))],
        };
        let expected = [file, root.join("a"), root.join("b")];
        assert_eq!(lists.missing(), HashSet::from(expected));
    }

    #[test]
    fn a_row_runs_and_has_actions_that_keep_the_cursor() {
        type Choice = &'static str;
        let press = |menu: &mut Actions<Choice>, key| {
            let event = gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            };
            let inside = menu.submenu_key(&event);
            (inside, menu.key(&event).flatten())
        };
        let rows = |names: &[Choice]| {
            let mut rows = Actions::wide(Default::default());
            rows.push("Bookmarks", "", None);
            for name in names {
                let mut more = Actions::wide(Default::default());
                more.push("Remove", "", Some("remove"));
                let row = rows.push(*name, "", Some(*name));
                row.full = Some((*name).into());
                row.submenu = Some(Box::new(more));
            }
            rows
        };
        let mut menu = Actions::wide(Default::default());
        menu.push("Other", "", Some("other"));
        menu.replace_first(0, rows(&["a", "b"]));
        assert_eq!(press(&mut menu, "right"), (false, None));
        press(&mut menu, "down");
        assert_eq!(press(&mut menu, "enter"), (false, Some("a")));
        for key in ["right", "menu", "shift-f10"] {
            assert_eq!(press(&mut menu, key), (true, None));
            assert_eq!(press(&mut menu, "enter"), (true, Some("remove")));
            assert_eq!(press(&mut menu, "left"), (true, None));
        }
        menu.replace_first(3, rows(&["b", "a"]));
        assert_eq!(press(&mut menu, "enter").1, Some("a"));
        menu.replace_first(3, rows(&["b"]));
        assert_eq!(press(&mut menu, "enter").1, Some("other"));
        menu.replace_first(2, Actions::wide(Default::default()));
        assert_eq!(press(&mut menu, "enter").1, Some("other"));
        assert_eq!(press(&mut menu, "right"), (false, None));
    }
}
