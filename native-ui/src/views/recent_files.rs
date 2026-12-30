//! Files shown in Editor panes, newest first. One private file is the only copy
//! of the list, so all windows and the next start agree.
use super::{
    Kind, Views, filename,
    navigation::Visit,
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
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    rc::Rc,
};

const KEPT: usize = 100;

fn read(path: &Path) -> Vec<PathBuf> {
    let saved = fs::read(path).ok();
    let list = saved.and_then(|data| serde_json::from_slice::<Vec<PathBuf>>(&data).ok());
    let mut list = list.unwrap_or_default();
    // The root of a Windows share is absolute but names no file.
    list.retain(|path| path.is_absolute() && path.file_name().is_some());
    list.truncate(KEPT);
    list
}

fn change(path: &Path, edit: impl FnOnce(&mut Vec<PathBuf>)) -> io::Result<()> {
    let old = read(path);
    let mut new = old.clone();
    edit(&mut new);
    if new == old {
        return Ok(());
    }
    let folder = path.parent().unwrap();
    fs::create_dir_all(folder)?;
    // Only the user can read a temporary file, and it keeps its permissions.
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&serde_json::to_vec(&new)?)?;
    files::publish(file, path)
}

/// The last access to the file. The next one waits for it.
#[derive(Default)]
struct Queue(Option<Task<()>>);
impl gpui::Global for Queue {}

fn enqueue(cx: &mut App, work: impl FnOnce(&Path) -> io::Result<()> + Send + 'static) {
    let last = cx.default_global::<Queue>().0.take();
    let task = cx.background_spawn(async move {
        if let Some(last) = last {
            last.await;
        }
        let path = files::state_dir().map(|dir| dir.join("recent-files.json"));
        if let Err(e) = path.and_then(|path| work(&path)) {
            eprintln!("Cannot save the file history. {e}");
        }
    });
    cx.global_mut::<Queue>().0 = Some(task);
}

pub(super) fn remember(path: Option<&Path>, cx: &mut App) {
    // JSON cannot hold a name that is not UTF-8.
    if let Some(path) = path.filter(|path| path.is_absolute() && path.to_str().is_some()) {
        let path = path.to_owned();
        enqueue(cx, move |file| {
            change(file, |list| put_first(list, &path, KEPT))
        });
    }
}

pub(super) fn relocate(moves: &[Relocation<'_>], cx: &mut App) {
    let moves: Vec<_> = moves
        .iter()
        .map(|&(from, to)| (from.to_owned(), to.map(Path::to_owned)))
        .collect();
    enqueue(cx, move |file| {
        change(file, |list| {
            for (from, to) in &moves {
                follow(list, (from, to.as_deref()));
            }
        })
    });
}

fn follow(list: &mut Vec<PathBuf>, moved: Relocation<'_>) {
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
    Clear,
}

pub(super) struct Menu {
    files: Vec<PathBuf>,
    initial: String,
    text: String,
    actions: Actions<Choice>,
    placement: Rc<Cell<(Bounds<Pixels>, Pixels)>>,
    _load: Task<()>,
    _subscriptions: [Subscription; 3],
}

fn available(mut paths: Vec<PathBuf>, current: Option<&Path>) -> Vec<PathBuf> {
    // As with recent folders, don't ask an unavailable server for metadata.
    let mounts = files::mount_points();
    paths.retain(|p| {
        Some(p.as_path()) != current && (files::on_slow_mount(&mounts, p) || p.is_file())
    });
    paths
}

fn choices(paths: &[PathBuf], initial: &str, text: &str) -> Actions<Choice> {
    let mut actions = Actions::wide(Default::default());
    let query = if text == initial {
        String::new()
    } else {
        text.to_lowercase()
    };
    let home = std::env::home_dir();
    for path in paths {
        if !query.is_empty()
            && !path.to_string_lossy().to_lowercase().contains(&query)
            && !short_path(path, home.as_deref())
                .to_lowercase()
                .contains(&query)
        {
            continue;
        }
        let name = filename(path);
        let folder = short_path(path.parent().unwrap(), home.as_deref());
        let item = actions.push(name.clone(), "", Some(Choice::File(path.clone())));
        item.full = Some(format!("{name} · {folder}").into());
        item.path = Some(folder.into());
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
        self.actions.contains(at)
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
        let current = self.file.clone();
        let (tx, saved) = async_channel::bounded(1);
        enqueue(cx, move |file| {
            let _ = tx.try_send(read(file));
            Ok(())
        });
        let found = cx.background_spawn(async move {
            let saved = saved.recv().await.unwrap_or_default();
            (!saved.is_empty()).then(|| available(saved, current.as_deref()))
        });
        let load = cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |v, cx| {
                let Some(files) = found else {
                    return v.close_recent_files(cx);
                };
                if let Some(menu) = &mut v.nav.recent {
                    menu.files = files;
                    menu.actions = choices(&menu.files, &menu.initial, &menu.text);
                    cx.notify();
                }
            });
        });
        let typing = cx.observe(&self.nav.file_address, |v, field, cx| {
            let field = field.read(cx);
            if let Some(menu) = &mut v.nav.recent
                && !field.composing()
                && menu.text != field.text()
            {
                menu.text = field.text().to_owned();
                menu.actions = choices(&menu.files, &menu.initial, &menu.text);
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
        self.nav.recent = Some(Box::new(Menu {
            files: vec![],
            initial: text.clone(),
            text,
            actions: Actions::wide(Default::default()),
            placement: Default::default(),
            _load: load,
            _subscriptions: [typing, blur, activation],
        }));
        cx.notify();
    }

    pub(super) fn close_recent_files(&mut self, cx: &mut Context<Self>) {
        if self.nav.recent.take().is_some() {
            cx.notify();
        }
    }

    fn choose_recent(&mut self, choice: Option<Choice>, _: &mut Window, cx: &mut Context<Self>) {
        self.close_recent_files(cx);
        match choice {
            Some(Choice::File(path)) => self.visit_folder(path, Visit::File, cx),
            Some(Choice::Clear) => {
                enqueue(cx, |file| change(file, Vec::clear));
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
        if menu.actions.is_empty()
            || e.keystroke.modifiers != Modifiers::default()
            || !matches!(key, "up" | "down" | "escape" | "enter")
        {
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

    #[test]
    fn the_file_keeps_the_newest_paths_and_nothing_harmful() {
        let temp = files::tempdir().unwrap();
        let file = temp.path().join("new/recent-files.json");
        let path = |i: usize| temp.path().join(i.to_string());
        for i in (0..120).chain([110]) {
            change(&file, |list| put_first(list, &path(i), KEPT)).unwrap();
        }
        let list = read(&file);
        assert_eq!(list.len(), 100);
        assert_eq!(list[..3], [path(110), path(119), path(118)]);
        assert_eq!(list.last(), Some(&path(20)));
        change(&file, Vec::clear).unwrap();
        assert!(read(&file).is_empty());
        let root = temp.path().ancestors().last().unwrap();
        let odd = [Path::new("relative"), root, &path(1)];
        fs::write(&file, serde_json::to_vec(&odd).unwrap()).unwrap();
        assert_eq!(read(&file), [path(1)]);
        fs::write(&file, "damaged").unwrap();
        assert!(read(&file).is_empty());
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
        std::fs::write(&current, "").unwrap();
        std::fs::write(&other, "").unwrap();
        let paths = vec![
            current.clone(),
            root.join("missing"),
            root.into(),
            other.clone(),
        ];
        assert_eq!(available(paths, Some(&current)), [other]);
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
        let mut menu = choices(&paths, "current", "current");
        assert!(!menu.entered());
        press(&mut menu, "down");
        assert!(matches!(press(&mut menu, "enter"), Some(Choice::File(p)) if p == paths[0]));
        for term in ["sRC", "SECOND"] {
            let mut menu = choices(&paths, "current", term);
            press(&mut menu, "down");
            assert!(matches!(press(&mut menu, "enter"), Some(Choice::File(p)) if p == paths[1]));
            press(&mut menu, "down");
            assert!(matches!(press(&mut menu, "enter"), Some(Choice::Clear)));
        }
        assert!(choices(&paths, "current", "absent.txt").is_empty());
        let mut menu = choices(&[], "current", "current");
        press(&mut menu, "down");
        assert!(matches!(press(&mut menu, "enter"), Some(Choice::Clear)));
    }
}
