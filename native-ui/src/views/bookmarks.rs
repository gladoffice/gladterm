//! Folders and files that the user keeps at hand, in the order of the user. One
//! private file holds both lists for all windows. Drawing uses the copy in memory.
use super::{
    Kind, Views, data::Entry, display_path, filename, msg, project::short_path,
    recent_files::path_has, tip, tr, transfer::Relocation, transfer::relocated,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum List {
    Folders,
    Files,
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

    /// `folder` tells what moved. That of a link is not known.
    fn follow(&mut self, from: &Path, to: &Path, folder: Option<bool>) {
        for (marks, folders) in [(&mut self.folders, true), (&mut self.files, false)] {
            // Without the kind, do not decide which of two bookmarks is right.
            if folder.is_none() && marks.iter().any(|mark| mark.path == to) {
                continue;
            }
            let new = |mark: &Bookmark| {
                // One of the other kind was for something that is gone.
                let goes = |folder| folder == (folders || mark.path != from);
                let path = relocated(&mark.path, (from, Some(to)));
                // JSON cannot hold a name that is not UTF-8.
                path.filter(|path| folder.is_none_or(goes) && path.to_str().is_some())
            };
            // A bookmark at the destination was for something that is gone.
            let taken: HashSet<_> = marks.iter().filter_map(new).collect();
            marks.retain(|mark| !taken.contains(&mark.path));
            for mark in marks {
                mark.path = new(mark).unwrap_or_else(|| mark.path.clone());
            }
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
    fn missing(&self) -> HashSet<(List, PathBuf)> {
        let mounts = files::mount_points();
        let folders = self.folders.iter().map(|mark| (List::Folders, &mark.path));
        let files = self.files.iter().map(|mark| (List::Files, &mark.path));
        let there = |list, path: &Path| match list {
            List::Folders => path.is_dir(),
            List::Files => path.is_file(),
        };
        folders
            .chain(files)
            .filter(|(list, path)| !files::on_slow_mount(&mounts, path) && !there(*list, path))
            .map(|(list, path)| (list, path.clone()))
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
#[derive(PartialEq)]
pub(crate) struct Bookmarks {
    lists: Lists,
    missing: HashSet<(List, PathBuf)>,
}
impl Global for Bookmarks {}

/// Whether a check of the targets runs.
#[derive(Default)]
struct Looking(bool);
impl Global for Looking {}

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
            let shown = cx.try_global::<Bookmarks>();
            let missing = shown.map(|shown| shown.missing.clone());
            if show(lists, missing.unwrap_or_default(), cx) {
                look(cx);
            }
        });
        Ok(())
    })
}

/// Tell the views only about a difference.
fn show(lists: Lists, missing: HashSet<(List, PathBuf)>, cx: &mut App) -> bool {
    let new = Bookmarks { lists, missing };
    let differs = cx.try_global::<Bookmarks>() != Some(&new);
    if differs {
        cx.set_global(new);
    }
    differs
}

/// Check the targets. One that never answers must hold only one thread, so what
/// comes in the meantime waits for the same result.
fn look(cx: &mut App) {
    if std::mem::replace(&mut cx.default_global::<Looking>().0, true) {
        return;
    }
    let lists = cx.global::<Bookmarks>().lists.clone();
    let found = cx.background_spawn(async move { (lists.missing(), lists) });
    cx.spawn(async move |cx| {
        let (missing, lists) = found.await;
        cx.update(|cx| {
            cx.set_global(Looking(false));
            if cx.global::<Bookmarks>().lists == lists {
                show(lists, missing, cx);
            } else {
                look(cx);
            }
        });
    })
    .detach();
}

/// Another process can have changed the file.
pub(crate) fn refresh(cx: &App) {
    let done = update(read, cx);
    cx.spawn(async move |cx| match done.await {
        Ok(()) => cx.update(look),
        Err(error) => eprintln!("{error}"),
    })
    .detach();
}

/// Bookmarks go along with what moves. Those of deleted items stay.
pub(super) fn relocate(
    moves: &[Relocation<'_>],
    folders: &[Option<bool>],
    cx: &mut Context<Views>,
) {
    let moves: Vec<_> = moves
        .iter()
        .zip(folders)
        .filter_map(|(&(from, to), folder)| Some((from.to_owned(), to?.to_owned(), *folder)))
        .collect();
    if !moves.is_empty() {
        let follow = move |lists: &mut Lists| {
            for (from, to, folder) in &moves {
                lists.follow(from, to, *folder);
            }
        };
        save(follow, Views::bookmark_failed, cx);
    }
}

pub(crate) fn has(list: List, path: &Path, cx: &App) -> bool {
    let shown = cx.try_global::<Bookmarks>();
    shown.is_some_and(|shown| shown.lists.has(list, path))
}

/// The list for an entry of a folder. A link can lead to a folder.
pub(super) fn list_of(item: &Entry, cx: &App) -> List {
    if item.is_dir || item.link && has(List::Folders, &item.path, cx) {
        List::Folders
    } else {
        List::Files
    }
}

/// What a button or a menu offers for a path, and its label.
pub(super) fn change_of(list: List, path: &Path, cx: &App) -> (&'static str, Edit) {
    if has(list, path, cx) {
        (tr("Remove bookmark"), Edit::Remove)
    } else {
        (tr("Add bookmark"), Edit::Add)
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
        if !named && !path_has(path, query, home) {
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
        let gone = shown.missing.contains(&(list, path.clone()));
        let full = [
            Some(label.as_str()),
            place.as_deref(),
            // The title above the rows is not spoken.
            Some(tr("Bookmarks")),
            gone.then(|| tr("Missing")),
        ];
        let full = full.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let row = rows.push(label, "", Some(open(path.clone())));
        row.full = Some(full.into());
        row.path = place.map(Into::into);
        row.target = Some(path.clone());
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
    save(move |lists| lists.edit(list, path, edit), report, cx);
}

fn save<T: 'static>(
    edit: impl FnOnce(&mut Lists) + Send + 'static,
    report: fn(&mut T, String),
    cx: &mut Context<T>,
) {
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
    pub(crate) fn toggle_bookmark(&mut self, w: &Window, cx: &mut Context<Self>) -> bool {
        let Some((list, path)) = self.bookmark_target() else {
            return false;
        };
        let (path, (_, edit)) = (path.to_owned(), change_of(list, path, cx));
        self.edit_bookmark(list, path, edit, w, cx);
        true
    }

    pub(super) fn edit_entry_bookmark(&mut self, item: Entry, edit: Edit, cx: &mut Context<Self>) {
        let (mut list, path) = (list_of(&item, cx), item.path);
        let link = (item.link && matches!(edit, Edit::Add)).then(|| path.clone());
        let look = cx.background_spawn(async move { link.is_some_and(|path| path.is_dir()) });
        cx.spawn(async move |this, cx| {
            if look.await {
                list = List::Folders;
            }
            let _ = this.update(cx, |_, cx| {
                let edit = move |lists: &mut Lists| lists.edit(list, path, edit);
                save(edit, Self::bookmark_failed, cx);
            });
        })
        .detach();
    }

    /// Put the button into the end of an address field. In a narrow pane
    /// only a bookmark is visible without the pointer.
    pub(super) fn with_bookmark(&self, field: impl IntoElement, cx: &Context<Self>) -> Div {
        let row = div().relative().flex().flex_1().min_w_0().group(ADDRESS);
        let (draft, open) = match self.kind {
            Kind::Editor => (&self.nav.file_address, self.shown_file()),
            _ => (&self.nav.address, self.root.to_string_lossy().into_owned()),
        };
        let draft = draft.read(cx);
        // While the user types, the address does not name the target.
        let target = self.bookmark_target().filter(|_| draft.text() == open);
        draft.button_room.set(target.is_some());
        let Some((list, path)) = target else {
            return row.child(field);
        };
        let marked = has(list, path, cx);
        // The keyboard has to see where it is.
        let hidden = !marked && self.bar_width() < px(432.) && !crate::button::reaching();
        let theme = Theme::get(cx);
        let ui = theme.ui_on(theme.input);
        let (label, _) = change_of(list, path, cx);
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
            .on_click(cx.listener(|v, _, w, cx| {
                v.toggle_bookmark(w, cx);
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
        let cut =
            r#"{"folders":[],"files":[]}"#.to_owned() + &" ".repeat(files::STATE_SIZE as usize);
        for text in [
            &cut,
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
        lists.follow(&root.join("old"), &root.join("new"), Some(true));
        let root = root.as_path();
        let folders = ["new", "other", "new/sub"].map(|name| root.join(name));
        assert_eq!(paths(&lists.folders), folders);
        assert_eq!(lists.folders[0].name.as_deref(), Some("old"));
        // The moved one replaces what stood there, on either side of it.
        let files = ["new/a", "older"].map(|name| root.join(name));
        assert_eq!(paths(&lists.files), files);
        lists.files.insert(0, mark("last/a"));
        lists.follow(&root.join("new"), &root.join("last"), None);
        let files = ["last/a", "older"].map(|name| root.join(name));
        assert_eq!(paths(&lists.files), files);
        assert_eq!(lists.files[0].name.as_deref(), Some("old/a"));
    }

    #[test]
    fn only_bookmarks_of_what_moved_go_along() {
        let root = std::env::temp_dir();
        let marks = || {
            let mark = |name| Bookmark {
                path: root.join(name),
                name: None,
            };
            vec![mark("a"), mark("b"), mark("a/c")]
        };
        let lists = Lists {
            folders: marks(),
            files: marks(),
        };
        let (a, b) = (root.join("a"), root.join("b"));
        let (mut file, mut folder) = (lists.clone(), lists.clone());
        file.follow(&a, &b, Some(false));
        assert_eq!(file.folders, lists.folders);
        assert_eq!(paths(&file.files), [&b, &a.join("c")]);
        folder.follow(&a, &b, Some(true));
        assert_eq!(paths(&folder.folders), [&b, &b.join("c")]);
        assert_eq!(paths(&folder.files), [&a, &b, &b.join("c")]);
        // Nobody knows what a link leads to, so neither bookmark goes away.
        let mut link = lists.clone();
        link.follow(&a, &b, None);
        assert_eq!(link, lists);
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
        let missing = [
            (List::Folders, file),
            (List::Folders, root.join("a")),
            (List::Files, root.join("b")),
        ];
        assert_eq!(lists.missing(), HashSet::from(missing));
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
        // All have the same texts, as `/work` with the name `shop` and `/work/shop`.
        let rows = |names: &[Choice]| {
            let mut rows = Actions::wide(Default::default());
            rows.push("Bookmarks", "", None);
            for name in names {
                let mut more = Actions::wide(Default::default());
                more.push("Rename", "", Some("rename"));
                more.push("Remove", "", Some("remove"));
                let row = rows.push("shop", "", Some(*name));
                row.target = Some(name.into());
                row.submenu = Some(Box::new(more));
            }
            rows
        };
        let mut menu = Actions::wide(Default::default());
        menu.push("Other", "", Some("other"));
        menu.replace(0..0, rows(&["a", "b"]));
        assert_eq!(press(&mut menu, "right"), (false, None));
        press(&mut menu, "down");
        assert_eq!(press(&mut menu, "enter"), (false, Some("a")));
        for key in ["right", "menu", "shift-f10"] {
            assert_eq!(press(&mut menu, key), (true, None));
            press(&mut menu, "down");
            assert_eq!(press(&mut menu, "enter"), (true, Some("remove")));
            // A check of the targets draws the same rows again.
            menu.replace(0..3, rows(&["a", "b"]));
            assert_eq!(press(&mut menu, "enter"), (true, Some("remove")));
            assert_eq!(press(&mut menu, "left"), (true, None));
        }
        press(&mut menu, "right");
        menu.replace(0..3, rows(&["b", "a"]));
        assert_eq!(press(&mut menu, "enter").1, Some("a"));
        menu.replace(0..3, rows(&["b"]));
        assert_eq!(press(&mut menu, "enter").1, None);
        press(&mut menu, "up");
        menu.replace(0..2, Actions::wide(Default::default()));
        assert_eq!(press(&mut menu, "enter").1, Some("other"));
        assert_eq!(press(&mut menu, "right"), (false, None));
    }

    #[test]
    fn a_second_return_after_a_move_to_the_end_removes_nothing() {
        // A filter shows only this one, so its row stays where it is.
        let rows = |last: bool| {
            let mut more = Actions::wide(Default::default());
            more.push("Move down", "", (!last).then_some("down"));
            more.push("Remove", "", Some("remove"));
            let mut rows = Actions::wide(Default::default());
            let row = rows.push("a", "", Some("a"));
            row.target = Some("a".into());
            row.submenu = Some(Box::new(more));
            rows
        };
        let mut menu = rows(false);
        let press = |menu: &mut Actions<_>, key| {
            menu.key(&gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            })
        };
        press(&mut menu, "down");
        press(&mut menu, "right");
        assert_eq!(press(&mut menu, "enter"), Some(Some("down")));
        menu.replace(0..1, rows(true));
        assert_eq!(press(&mut menu, "enter"), Some(Some("a")));
    }
}
