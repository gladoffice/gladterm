//! Files shown in Editor panes across all windows, newest first.
use super::{Views, filename, navigation::Visit, project::short_path, tr};
use crate::{context_menu::Actions, platform::files};
use gpui::{
    App, Bounds, Context, Div, KeyDownEvent, Modifiers, Pixels, Point, Subscription, Task, Window,
    prelude::*, px,
};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

const KEPT: usize = 100;

#[derive(Default)]
struct Recent(Vec<PathBuf>);
impl gpui::Global for Recent {}

impl Recent {
    fn record(&mut self, path: &Path) {
        if path.is_absolute() && self.0.first().is_none_or(|first| first != path) {
            self.0.retain(|other| other != path);
            self.0.insert(0, path.to_owned());
            self.0.truncate(KEPT);
        }
    }

    fn restore(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if self.0.len() == KEPT {
                break;
            }
            if path.is_absolute() && !self.0.contains(&path) {
                self.0.push(path);
            }
        }
    }
}

pub(crate) fn paths(cx: &App) -> Vec<PathBuf> {
    cx.try_global::<Recent>()
        .map_or_else(Vec::new, |r| r.0.clone())
}

pub(crate) fn restore(paths: Vec<PathBuf>, cx: &mut App) {
    cx.default_global::<Recent>().restore(paths);
}

pub(super) fn remember(path: Option<&Path>, cx: &mut App) {
    if let Some(path) = path {
        cx.default_global::<Recent>().record(path);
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
    if !actions.is_empty() {
        actions
            .push(tr("Clear history"), "", Some(Choice::Clear))
            .divider = true;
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
        let files = paths(cx);
        if files.is_empty() {
            return;
        }
        let current = self.file.clone();
        let read = cx.background_spawn(async move { available(files, current.as_deref()) });
        let load = cx.spawn(async move |this, cx| {
            let files = read.await;
            let _ = this.update(cx, |v, cx| {
                if files.is_empty() {
                    v.close_recent_files(cx);
                } else if let Some(menu) = &mut v.nav.recent {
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

    fn choose_recent(&mut self, choice: Option<Choice>, w: &mut Window, cx: &mut Context<Self>) {
        self.close_recent_files(cx);
        match choice {
            Some(Choice::File(path)) => self.visit_folder(path, Visit::File, cx),
            Some(Choice::Clear) => {
                cx.default_global::<Recent>().0.clear();
                self.restore_file_address(cx);
                w.focus(&self.editor_focus, cx);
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
    fn opened_files_take_precedence_over_restored_paths() {
        let root = std::env::temp_dir();
        let file = |i: usize| root.join(i.to_string());
        let mut recent = Recent::default();
        recent.record(&file(2));
        recent.record(Path::new("relative"));
        recent.restore(vec!["relative".into(), file(1), file(2), file(1)]);
        assert_eq!(recent.0, [file(2), file(1)]);
        recent.restore((3..120).map(file).collect());
        recent.record(&file(4));
        recent.record(&file(0));
        assert_eq!(recent.0.len(), 100);
        assert_eq!(recent.0[..5], [file(0), file(4), file(2), file(1), file(3)]);
        assert_eq!(recent.0.last(), Some(&file(99)));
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
    }
}
