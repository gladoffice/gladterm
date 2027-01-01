//! Files shown in Editor panes, newest first. One private file is the only copy
//! of the list, so all windows and the next start agree.
use super::{
    Kind, Views,
    bookmarks::{self, Bookmarks, Edit, List},
    filename,
    project::{put_first, short_path},
    tr,
    transfer::{Relocation, relocated},
};
use crate::{context_menu::Actions, platform::files};
use gpui::{
    App, Bounds, Context, Div, KeyDownEvent, Modifiers, Pixels, Point, Subscription, Task, Window,
    prelude::*, px,
};
use std::{
    cell::Cell,
    io,
    path::{Path, PathBuf},
    rc::Rc,
};

const KEPT: usize = 100;

/// Only a missing file is an empty list. What cannot be read stays until the user
/// clears it.
fn read(path: &Path) -> io::Result<Vec<PathBuf>> {
    let mut list: Vec<PathBuf> = files::read_state(path)?;
    // The root of a Windows share is absolute but names no file.
    list.retain(|path| path.is_absolute() && path.file_name().is_some());
    list.truncate(KEPT);
    Ok(list)
}

fn change(path: &Path, edit: impl FnOnce(&mut Vec<PathBuf>)) -> io::Result<()> {
    let _turn = files::lock_state(path)?;
    let old = read(path)?;
    let mut new = old.clone();
    edit(&mut new);
    if new == old {
        return Ok(());
    }
    files::write_state(path, &new)
}

fn clear(path: &Path) -> io::Result<()> {
    let _turn = files::lock_state(path)?;
    files::write_state(path, &[(); 0])
}

const NAME: &str = "recent-files.json";

/// Call this only when the user opens a file. A load or a rename must not bring
/// back what was cleared.
pub(super) fn remember(path: &Path) {
    // JSON cannot hold a name that is not UTF-8.
    if path.is_absolute() && path.to_str().is_some() {
        let path = path.to_owned();
        files::with_state(NAME, move |file| {
            change(file, |list| put_first(list, &path, KEPT))
        });
    }
}

pub(super) fn relocate(moves: &[Relocation<'_>]) {
    let moves: Vec<_> = moves
        .iter()
        .map(|&(from, to)| (from.to_owned(), to.map(Path::to_owned)))
        .collect();
    files::with_state(NAME, move |file| {
        change(file, |list| {
            for (from, to) in &moves {
                follow(list, (from, to.as_deref()));
            }
        })
    });
}

fn follow(list: &mut Vec<PathBuf>, moved: Relocation<'_>) {
    if !list.iter().any(|path| path.starts_with(moved.0)) {
        return;
    }
    for path in std::mem::take(list) {
        let path = if path.starts_with(moved.0) {
            relocated(&path, moved).filter(|path| path.to_str().is_some())
        } else {
            Some(path)
        };
        list.extend(path.filter(|path| !list.contains(path)));
    }
}

#[derive(Clone)]
enum Choice {
    File(PathBuf),
    Bookmark(PathBuf, Edit),
    Clear,
}

pub(super) struct Menu {
    /// None until it is read, and without a history.
    files: Option<Vec<PathBuf>>,
    loading: bool,
    initial: String,
    text: String,
    actions: Actions<Choice>,
    placement: Rc<Cell<(Bounds<Pixels>, Pixels)>>,
    _load: Task<()>,
    _subscriptions: [Subscription; 4],
}

fn available(mut paths: Vec<PathBuf>, current: Option<&Path>) -> Vec<PathBuf> {
    // As with recent folders, don't ask an unavailable server for metadata.
    let mounts = files::mount_points();
    paths.retain(|p| {
        Some(p.as_path()) != current && (files::on_slow_mount(&mounts, p) || p.is_file())
    });
    paths
}

/// Whether the path as a menu shows it has this text in small letters.
pub(super) fn path_has(path: &Path, query: &str, home: Option<&Path>) -> bool {
    path.to_string_lossy().to_lowercase().contains(query)
        || short_path(path, home).to_lowercase().contains(query)
}

/// What the user typed to filter the list.
fn query(initial: &str, text: &str) -> String {
    if text == initial {
        String::new()
    } else {
        text.to_lowercase()
    }
}

fn choices<'a>(paths: impl IntoIterator<Item = &'a PathBuf>, query: &str) -> Actions<Choice> {
    let mut actions = Actions::wide(Default::default());
    let home = std::env::home_dir();
    for path in paths {
        if !path_has(path, query, home.as_deref()) {
            continue;
        }
        let name = filename(path);
        let folder = short_path(path.parent().unwrap(), home.as_deref());
        let item = actions.push(name.clone(), "", Some(Choice::File(path.clone())));
        item.full = Some(format!("{name} · {folder}").into());
        item.path = Some(folder.into());
        item.target = Some(path.clone());
    }
    // Without a match, a path that is being typed needs no menu.
    let files = !actions.is_empty();
    if files || query.is_empty() {
        let clear = actions.push(tr("Clear history"), "", Some(Choice::Clear));
        clear.divider = files;
    }
    actions
}

impl Menu {
    pub(super) fn contains(&self, at: Point<Pixels>) -> bool {
        self.actions.contains(at) || self.actions.in_submenu(at)
    }

    /// The bookmarks, then the other files.
    fn rows(&self, cx: &App) -> Actions<Choice> {
        let query = query(&self.initial, &self.text);
        let mut rows = bookmarks::rows(List::Files, &query, Choice::File, Choice::Bookmark, cx);
        rows.replace(rows.len()..rows.len(), self.others(cx));
        rows
    }

    fn others(&self, cx: &App) -> Actions<Choice> {
        let Some(files) = &self.files else {
            return Actions::wide(Default::default());
        };
        let others = files.iter();
        let others = others.filter(|path| !bookmarks::has(List::Files, path, cx));
        choices(others, &query(&self.initial, &self.text))
    }

    pub(super) fn measure(&self, pane: Div) -> Div {
        if self.actions.is_empty() {
            return pane;
        }
        let placement = self.placement.clone();
        pane.on_children_prepainted(move |children, w, _| {
            if let (Some(bar), Some(last)) = (children.first(), children.last()) {
                // One to twelve 32-pixel menu rows plus the panel padding and border.
                let room = last.bottom() - bar.bottom() - px(4.);
                let height = room.clamp(px(42.), px(394.));
                let next = (*bar, height);
                if placement.replace(next) != next {
                    w.request_animation_frame();
                }
            }
        })
    }

    pub(super) fn render(&self, cx: &Context<Views>) -> Option<impl IntoElement + use<>> {
        let (bar, height) = self.placement.get();
        if self.actions.is_empty() || height == px(0.) {
            return None;
        }
        Some(
            self.actions
                .render_beside(bar, Some(height), cx, Views::choose_recent),
        )
    }
}

impl Views {
    pub(super) fn show_recent_files(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.nav.recent.is_some() || self.editor_composing(cx) {
            return;
        }
        bookmarks::refresh(cx);
        let current = self.file.clone();
        let (tx, saved) = async_channel::bounded(1);
        files::with_state(NAME, move |file| {
            let _ = tx.try_send(read(file));
            Ok(())
        });
        let found = cx.background_spawn(async move {
            match saved.recv().await.ok()? {
                Ok(list) if list.is_empty() => None,
                // An unreadable file can still be cleared.
                list => Some(available(list.unwrap_or_default(), current.as_deref())),
            }
        });
        let load = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |v, cx| {
                let Some(menu) = &mut v.nav.recent else {
                    return;
                };
                menu.files = found;
                menu.loading = false;
                // Until now only the bookmarks were there.
                let others = menu.others(cx);
                let end = menu.actions.len();
                menu.actions.replace(end..end, others);
                if menu.files.is_none() && menu.actions.is_empty() {
                    return v.close_recent_files(cx);
                }
                cx.notify();
            });
        });
        let typing = cx.observe(&self.nav.file_address, |v, field, cx| {
            let field = field.read(cx);
            if let Some(menu) = &mut v.nav.recent
                && !field.composing()
                && menu.text != field.text()
            {
                menu.text = field.text().to_owned();
                menu.actions = menu.rows(cx);
                cx.notify();
            }
        });
        let marks = cx.observe_global::<Bookmarks>(|v, cx| {
            if let Some(menu) = &mut v.nav.recent {
                let rows = menu.rows(cx);
                let shown = menu.actions.len();
                menu.actions.replace(0..shown, rows);
                if shown > 0 && menu.actions.is_empty() && !menu.loading {
                    v.nav.recent = None;
                }
                cx.notify();
            }
        });
        let blur = cx.on_blur(&self.nav.file_focus, w, |v, _, cx| v.close_recent_files(cx));
        let activation = cx.observe_window_activation(w, |v, w, cx| {
            if !w.is_window_active() {
                v.close_recent_files(cx);
            }
        });
        let text = self.nav.file_address.read(cx).text().to_owned();
        self.menu = None;
        let mut menu = Box::new(Menu {
            files: None,
            loading: true,
            initial: text.clone(),
            text,
            actions: Actions::wide(Default::default()),
            placement: Default::default(),
            _load: load,
            _subscriptions: [typing, marks, blur, activation],
        });
        menu.actions = menu.rows(cx);
        self.nav.recent = Some(menu);
        cx.notify();
    }

    pub(super) fn close_recent_files(&mut self, cx: &mut Context<Self>) {
        if self.nav.recent.take().is_some() {
            cx.notify();
        }
    }

    fn choose_recent(&mut self, choice: Option<Choice>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Choice::Bookmark(path, edit)) = &choice
            && !edit.asks()
        {
            return self.edit_bookmark(List::Files, path.clone(), edit.clone(), w, cx);
        }
        self.close_recent_files(cx);
        match choice {
            Some(Choice::Bookmark(path, edit)) => {
                self.restore_file_address(cx);
                self.edit_bookmark(List::Files, path, edit, w, cx);
            }
            Some(Choice::File(path)) => self.visit_file(path, w, cx),
            Some(Choice::Clear) => {
                files::with_state(NAME, clear);
                self.restore_file_address(cx);
                cx.emit(Kind::Editor);
            }
            None => {}
        }
    }

    pub(super) fn recent_file_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(menu) = &mut self.nav.recent else {
            return false;
        };
        let key = e.keystroke.key.as_str();
        if key == "tab" || key == "enter" && !menu.actions.entered() {
            self.close_recent_files(cx);
            return false;
        }
        let listed = e.keystroke.modifiers == Modifiers::default()
            && matches!(key, "up" | "down" | "escape" | "enter");
        if menu.actions.is_empty() || !listed && !menu.actions.submenu_key(e) {
            return false;
        }
        if let Some(choice) = menu.actions.key(e) {
            self.choose_recent(choice, w, cx);
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_file_keeps_the_newest_paths_and_nothing_harmful() {
        let temp = files::tempdir().unwrap();
        let file = temp.path().join("new/recent-files.json");
        let path = |i: usize| temp.path().join(i.to_string());
        for i in (0..120).chain([110]) {
            change(&file, |list| put_first(list, &path(i), KEPT)).unwrap();
        }
        let list = read(&file).unwrap();
        assert_eq!(list.len(), 100);
        assert_eq!(list[..3], [path(110), path(119), path(118)]);
        assert_eq!(list.last(), Some(&path(20)));
        clear(&file).unwrap();
        assert!(read(&file).unwrap().is_empty());
        let root = temp.path().ancestors().last().unwrap();
        let odd = [Path::new("relative"), root, &path(1)];
        fs::write(&file, serde_json::to_vec(&odd).unwrap()).unwrap();
        assert_eq!(read(&file).unwrap(), [path(1)]);
        fs::write(&file, "damaged").unwrap();
        assert!(change(&file, |list| put_first(list, &path(2), KEPT)).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"damaged");
        clear(&file).unwrap();
        assert!(read(&file).unwrap().is_empty());
        assert!(read(temp.path()).is_err());
    }

    #[test]
    fn moved_files_keep_their_place_and_trashed_ones_leave() {
        let root = std::env::temp_dir();
        let paths = |names: &[&str]| names.iter().map(|n| root.join(n)).collect::<Vec<_>>();
        let mut list = paths(&["a", "old/b", "c", "old/d", "gone/e", "older"]);
        for (from, to) in [("old", Some("new")), ("gone", None), ("a", Some("c"))] {
            let to = to.map(|to| root.join(to));
            follow(&mut list, (&root.join(from), to.as_deref()));
        }
        assert_eq!(list, paths(&["c", "new/b", "new/d", "older"]));
    }

    #[test]
    fn only_other_existing_files_appear() {
        let temp = files::tempdir().unwrap();
        let root = temp.path();
        let current = root.join("current");
        let other = root.join("other");
        fs::write(&current, "").unwrap();
        fs::write(&other, "").unwrap();
        let paths = vec![
            current.clone(),
            root.join("missing"),
            root.into(),
            other.clone(),
        ];
        assert_eq!(available(paths, Some(&current)), [other]);
    }

    #[test]
    fn nothing_is_selected_when_the_row_of_the_cursor_goes() {
        let path = std::env::temp_dir().join("a");
        let press = |menu: &mut Actions<Choice>, key| {
            menu.key(&KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            })
        };
        // The last bookmark becomes the only recent file, or is nowhere.
        for (after, kept) in [(vec![&path], true), (vec![], false)] {
            let mut menu = Actions::wide(Default::default());
            menu.push("Bookmarks", "", None);
            let row = menu.push("a", "", Some(Choice::Bookmark(path.clone(), Edit::Remove)));
            row.target = Some(path.clone());
            let end = menu.len();
            menu.replace(end..end, choices([], ""));
            press(&mut menu, "down");
            let all = menu.len();
            menu.replace(0..all, choices(after, ""));
            assert_eq!(menu.entered(), kept);
            let chosen = press(&mut menu, "enter").flatten();
            assert!(!matches!(chosen, Some(Choice::Clear)));
            assert_eq!(matches!(chosen, Some(Choice::File(_))), kept);
        }
    }

    #[test]
    fn typing_filters_the_whole_path_and_clear_comes_last() {
        let root = std::env::temp_dir();
        let paths = [root.join("first.rs"), root.join("Src/Second.rs")];
        let press = |menu: &mut Actions<Choice>, key| {
            menu.key(&KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            })
            .flatten()
        };
        let mut menu = choices(&paths, &query("current", "current"));
        assert!(!menu.entered());
        press(&mut menu, "down");
        assert!(matches!(press(&mut menu, "enter"), Some(Choice::File(p)) if p == paths[0]));
        for term in ["sRC", "SECOND"] {
            let mut menu = choices(&paths, &query("current", term));
            press(&mut menu, "down");
            assert!(matches!(press(&mut menu, "enter"), Some(Choice::File(p)) if p == paths[1]));
            press(&mut menu, "down");
            assert!(matches!(press(&mut menu, "enter"), Some(Choice::Clear)));
        }
        assert!(choices(&paths, "absent.txt").is_empty());
        let mut menu = choices(&[], "");
        press(&mut menu, "down");
        assert!(matches!(press(&mut menu, "enter"), Some(Choice::Clear)));
    }
}
