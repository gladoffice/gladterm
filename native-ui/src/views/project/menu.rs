//! The button before the path of Files, Git and Search, and the menu that both
//! open. It offers the terminals to follow and the folders to go to.
use super::{Choice, SHOWN, recent, short_path};
use crate::{
    context_menu::{Actions, Item},
    i18n::{shortcut, tr},
    platform::{files, process::working_directory, shortcuts::words, ssh::mounts},
    tabs::session_title,
    theme::Theme,
    views::{
        Follow,
        bookmarks::{self, Bookmarks, List},
        instances,
    },
    wire::SessionList,
};
use gpui::{
    App, Bounds, ClickEvent, Context, Div, FocusHandle, KeyDownEvent, Modifiers, MouseButton,
    PathPromptOptions, Pixels, SharedString, Stateful, Subscription, Task, Window, div, prelude::*,
    px, rgb,
};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Where the button and the path were drawn last.
pub(crate) type Row = Rc<Cell<Bounds<Pixels>>>;

/// The keyboard stays in the field below which the menu opened.
pub(crate) struct FolderMenu {
    actions: Actions<Choice>,
    /// How many rows on top belong to the bookmarks.
    marks: usize,
    /// The recent folders, also those with a bookmark, and their rows at the end.
    recent: Vec<PathBuf>,
    recent_rows: usize,
    /// What had the keyboard before.
    pub before: Option<FocusHandle>,
    /// The path in the field. Another one means that the user types.
    pub text: String,
    _load: Task<()>,
    _marks: Subscription,
}

/// Choosing a checked row again stays in the folder.
pub(crate) fn check<'a>(
    actions: &'a mut Actions<Choice>,
    label: impl Into<SharedString>,
    shortcut: &'static str,
    choice: Choice,
    checked: bool,
) -> &'a mut Item<Choice> {
    let choice = if checked {
        Choice::Follow(Follow::Fixed)
    } else {
        choice
    };
    let item = actions.push(label, shortcut, Some(choice));
    item.checked = checked;
    item
}

struct Terminal {
    source: Follow,
    number: u64,
    name: String,
    folder: Option<PathBuf>,
}

async fn terminals(socket: String) -> Option<Vec<Terminal>> {
    let list = SessionList::named(&socket).await.ok()?;
    let instance = SharedString::from(list.instance);
    let running = list.entries.into_iter().filter(|e| e.exit.is_none());
    let terminals = running.map(|e| Terminal {
        source: Follow::Session {
            instance: instance.clone(),
            id: e.id,
        },
        number: e.id,
        name: e.name.unwrap_or_else(|| session_title(e.id)),
        folder: (e.current.map(PathBuf::from))
            // An older service does not tell the current folder.
            .or_else(|| working_directory(e.pid).ok())
            .or_else(|| e.directory.map(PathBuf::from)),
    });
    Some(terminals.collect())
}

/// What the menu lists below its first rows. Nothing if the service is away.
struct Found {
    terminals: Option<Vec<Terminal>>,
    mounts: Vec<mounts::Mount>,
    recent: Vec<PathBuf>,
}

/// The recent folders that still exist and that no other row of the menu has.
fn others(
    mut recent: Vec<PathBuf>,
    terminals: Option<&[Terminal]>,
    mounts: &[mounts::Mount],
) -> Vec<PathBuf> {
    let open = |path: &PathBuf| {
        let mut terminals = terminals.into_iter().flatten();
        terminals.any(|terminal| terminal.folder.as_ref() == Some(path))
    };
    recent.retain(|path| !open(path) && mounts.iter().all(|mount| mount.path != *path));
    // A server can be away. The table of mounts tells it without asking.
    let exists = |path: &PathBuf| files::slow(path) || path.is_dir();
    recent.into_iter().filter(exists).collect()
}

impl FolderMenu {
    /// Add the shared rows to those of the view. `follow` is what gets a check.
    /// Files gives its folder to also list the mounted ones.
    pub fn open<T: 'static>(
        mut actions: Actions<Choice>,
        follow: Follow,
        socket: Option<String>,
        files: Option<PathBuf>,
        find: fn(&mut T) -> Option<&mut Self>,
        cx: &mut Context<T>,
    ) -> Self {
        let own_rows = !actions.is_empty();
        let active = Follow::Active;
        let checked = follow == active;
        let label = tr("Active terminal in this window");
        check(&mut actions, label, "", Choice::Follow(active), checked).divider = own_rows;
        actions.push(tr("Choose folder…"), "", Some(Choice::Pick));
        // Read everything once, when the menu opens. Closing it drops the task.
        bookmarks::refresh(cx);
        let recent = recent(cx);
        let root = files.clone();
        let read = cx.background_spawn(async move {
            let terminals = match socket {
                Some(socket) => terminals(socket).await,
                None => Some(Vec::new()),
            };
            let mounts = root.map(|_| mounts::folders()).unwrap_or_default();
            Found {
                recent: others(recent, terminals.as_deref(), &mounts),
                mounts,
                terminals,
            }
        });
        let load = cx.spawn(async move |this, cx| {
            let found = read.await;
            let _ = this.update(cx, |view, cx| {
                if let Some(menu) = find(view) {
                    menu.fill(follow, found, files);
                    menu.show_recent(cx);
                    cx.notify();
                }
            });
        });
        let marks = cx.observe_global::<Bookmarks>(move |view, cx| {
            if let Some(menu) = find(view) {
                menu.show_bookmarks(cx);
                cx.notify();
            }
        });
        let mut menu = Self {
            actions,
            marks: 0,
            recent: Vec::new(),
            recent_rows: 0,
            before: None,
            text: String::new(),
            _load: load,
            _marks: marks,
        };
        menu.show_bookmarks(cx);
        menu
    }

    fn show_bookmarks(&mut self, cx: &App) {
        let rows = bookmarks::rows(List::Folders, "", Choice::Folder, Choice::Bookmark, cx);
        let shown = std::mem::replace(&mut self.marks, rows.len());
        self.actions.replace(0..shown, rows);
        self.show_recent(cx);
    }

    fn show_recent(&mut self, cx: &App) {
        let home = std::env::home_dir();
        let mut rows = Actions::wide(Default::default());
        let others = self.recent.iter();
        let others = others.filter(|path| !bookmarks::has(List::Folders, path, cx));
        for folder in others.take(SHOWN) {
            if rows.is_empty() {
                rows.push(tr("Recent folders"), "", None);
            }
            let path = SharedString::from(short_path(folder, home.as_deref()));
            let row = rows.push("", "", Some(Choice::Folder(folder.clone())));
            row.target = Some(folder.clone());
            row.full = Some(path.clone());
            row.path = Some(path);
        }
        let end = self.actions.len();
        let shown = std::mem::replace(&mut self.recent_rows, rows.len());
        self.actions.replace(end - shown..end, rows);
    }

    fn fill(&mut self, follow: Follow, found: Found, root: Option<PathBuf>) {
        let home = std::env::home_dir();
        let short = |path: &Path| SharedString::from(short_path(path, home.as_deref()));
        let actions = &mut self.actions;
        let title = |actions: &mut Actions<Choice>, text| {
            actions.push(tr(text), "", None).divider = true;
        };
        match found.terminals {
            None => title(actions, "Connection lost. Check the session list."),
            Some(terminals) => {
                if !terminals.is_empty() {
                    title(actions, "Session (PTY)");
                }
                for terminal in terminals {
                    let path = terminal.folder.as_deref().map(short);
                    let checked = terminal.source == follow;
                    let choice = Choice::Follow(terminal.source);
                    let row = check(actions, terminal.number.to_string(), "", choice, checked);
                    row.full = Some(match &path {
                        Some(path) => format!("{} · {path}", terminal.name).into(),
                        None => terminal.name.into(),
                    });
                    row.path = path;
                }
            }
        }
        if !found.mounts.is_empty() {
            title(actions, "Mounted remote folders");
            for mount in found.mounts {
                let checked = follow == Follow::Fixed && root.as_ref() == Some(&mount.path);
                let choice = Some(Choice::Folder(mount.path));
                actions.push(mount.label, mount.protocol, choice).checked = checked;
            }
        }
        self.recent = found.recent;
    }

    /// The arrow keys go into the list. Only there do other keys choose.
    /// Without a result the key belongs to the field. Tab also closes the menu,
    /// and so does Enter without a chosen row. The caller keeps the keys of an input method
    /// away.
    pub fn key(open: &mut Option<Self>, e: &KeyDownEvent) -> Option<Option<Choice>> {
        let menu = open.as_mut()?;
        let key = e.keystroke.key.as_str();
        let entered = menu.actions.entered();
        let plain = e.keystroke.modifiers == Modifiers::default();
        if key == "tab" || plain && key == "enter" && !entered {
            *open = None;
            return (key == "enter").then_some(None);
        }
        let list = matches!(key, "escape" | "up" | "down")
            || entered && matches!(key, "enter" | "home" | "end");
        if !(plain && list) && !menu.actions.submenu_key(e) {
            return None;
        }
        let pressed = menu.actions.key(e);
        if matches!(pressed, Some(None)) {
            *open = None;
        }
        Some(pressed.flatten())
    }

    pub fn render<T: 'static>(
        &self,
        row: &Row,
        cx: &Context<T>,
        apply: fn(&mut T, Option<Choice>, &mut Window, &mut Context<T>),
    ) -> impl IntoElement + use<T> {
        self.actions.render_beside(row.get(), None, cx, apply)
    }
}

/// Ask for a folder in the dialog of the system.
pub(crate) fn pick(cx: &App) -> impl Future<Output = anyhow::Result<Option<PathBuf>>> + use<> {
    let picker = cx.prompt_for_paths(PathPromptOptions {
        directories: true,
        files: false,
        multiple: false,
        prompt: Some(tr("Choose folder…").into()),
    });
    async move { Ok(picker.await??.and_then(|paths| paths.into_iter().next())) }
}

/// The icon of what a folder follows, and the number that belongs to it.
pub(crate) fn source(follow: &Follow, cx: &App) -> (Div, Option<String>) {
    match follow {
        Follow::Active => (crate::icon!("terminal", 16.), None),
        Follow::Session { id, .. } => (crate::icon!("terminal", 16.), Some(id.to_string())),
        Follow::Files(id) => {
            let number = instances::number(crate::views::Kind::Files, *id, cx);
            (
                crate::icon!("folder-open", 16.),
                number.map(|n| n.to_string()),
            )
        }
        // The folder stays after a terminal ended.
        Follow::Fixed | Follow::Auto | Follow::Closed => (crate::icon!("pin", 16.), None),
    }
}

/// The button that opens the menu. The label has the full text.
pub(crate) fn source_button<T: 'static>(
    icon: Option<Div>,
    text: Option<String>,
    label: &str,
    open: bool,
    cx: &Context<T>,
    toggle: fn(&mut T, &mut Window, &mut Context<T>),
) -> Stateful<Div> {
    let ui = Theme::get(cx).ui();
    crate::button::button("folder-source", label.replace('\n', ". "))
        .aria_expanded(open)
        .aria_keyshortcuts(words(shortcut("Ctrl+L")))
        .flex()
        .items_center()
        .justify_between()
        .min_w_0()
        .min_h(px(26.))
        .px_1()
        .rounded_md()
        .bg(rgb(if open { ui.hover } else { ui.control }))
        .text_color(rgb(ui.muted))
        .hover(move |s| s.bg(rgb(ui.hover)))
        .when(!open, |s| s.tooltip(crate::tabs::tip(label.to_owned())))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                toggle(v, w, cx);
            }),
        )
        .on_click(cx.listener(move |v, e, w, cx| {
            if matches!(e, ClickEvent::Keyboard(_)) {
                toggle(v, w, cx);
            }
        }))
        .child(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_1()
                .children(icon)
                .children(text.map(|text| div().min_w_0().truncate().child(text))),
        )
        .child(crate::icon!("chevron-down", 14.))
}

/// The button and the path, which share the menu.
pub(crate) fn folder_row(
    row: &Row,
    open: bool,
    button: impl IntoElement,
    path: Option<impl IntoElement>,
) -> Div {
    let row = row.clone();
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap_1()
        .child(button)
        .children(path)
        .on_children_prepainted(move |children, w, _| {
            if let (Some(first), Some(last)) = (children.first(), children.last()) {
                let bounds = first.union(last);
                if row.replace(bounds) != bounds && open {
                    w.request_animation_frame();
                }
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(menu: &mut Actions<Choice>, key: &'static str) -> Option<Option<Choice>> {
        menu.key(&KeyDownEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        })
    }

    #[test]
    fn recent_folders_leave_out_terminals_and_missing_ones() {
        let temp = files::tempdir().unwrap();
        let root = temp.path();
        let folder = |i: usize| {
            let path = root.join(i.to_string());
            std::fs::create_dir(&path).unwrap();
            path
        };
        let mut recent: Vec<_> = (0..SHOWN + 5).map(folder).collect();
        let terminal = Terminal {
            source: Follow::Active,
            number: 1,
            name: String::new(),
            folder: Some(recent[0].clone()),
        };
        recent.insert(2, root.join("missing"));
        let terminals = Some(std::slice::from_ref(&terminal));
        let shown = others(recent.clone(), terminals, &[]);
        assert_eq!(shown.len(), SHOWN + 4);
        assert_eq!(shown[..2], [recent[1].clone(), recent[3].clone()]);
        let mount = mounts::Mount {
            path: recent[1].clone(),
            protocol: "",
            label: String::new(),
            host: String::new(),
        };
        let shown = others(recent.clone(), terminals, &[mount]);
        assert_eq!(shown[0], recent[3]);
    }

    #[test]
    fn a_checked_row_stays_in_the_folder_when_it_is_chosen_again() {
        for checked in [false, true] {
            let mut menu = Actions::wide(Default::default());
            let choice = Choice::Follow(Follow::Active);
            check(&mut menu, "Active", "", choice, checked);
            assert!(!menu.entered());
            assert!(press(&mut menu, "down").is_none() && menu.entered());
            let expected = if checked {
                Follow::Fixed
            } else {
                Follow::Active
            };
            let chosen = press(&mut menu, "enter").flatten();
            assert!(matches!(chosen, Some(Choice::Follow(follow)) if follow == expected));
        }
    }
}
