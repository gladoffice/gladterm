//! Commands act on the captured entry, even if a directory refresh reorders the tree.
use super::transfer::{Change, Clip, Transfer};
use super::*;
use crate::context_menu::{Actions, matches_shortcut};
use gpui::{KeyDownEvent, Modifiers, Pixels, Point, Window};

#[derive(Clone, Copy)]
enum Action {
    Follow(Follow),
    Open,
    Cd,
    External,
    Reveal,
    Create(bool),
    CopyPath,
    CopyRelative,
    CopyName,
    Move,
    Rename,
    Trash,
    Store(Transfer),
    Paste,
}

type Binding = (&'static str, &'static str, Action);
const EXTERNAL: Binding = ("Open with default app", "Ctrl+Enter", Action::External);
const REVEAL: Binding = ("Open containing folder", "Alt+R", Action::Reveal);
const FILE: &[Binding] = &[("Open in Editor", "Enter", Action::Open), EXTERNAL, REVEAL];
const FOLDER: &[Binding] = &[
    ("Open folder", "Enter", Action::Open),
    ("Change terminal directory", "Alt+T", Action::Cd),
    EXTERNAL,
    REVEAL,
];
const PATHS: &[Binding] = &[
    ("Copy path", "Ctrl+Shift+C", Action::CopyPath),
    ("Copy relative path", "Ctrl+Alt+C", Action::CopyRelative),
    ("Copy name", "Alt+C", Action::CopyName),
];
const CREATE: &[Binding] = &[
    ("New file", "Ctrl+N", Action::Create(false)),
    ("New folder", "Ctrl+Shift+N", Action::Create(true)),
];
const PASTE: Binding = ("Paste", "Ctrl+V", Action::Paste);
const CLIPBOARD: &[Binding] = &[
    ("Cut", "Ctrl+X", Action::Store(Transfer::Move)),
    ("Copy", "Ctrl+C", Action::Store(Transfer::Copy)),
    PASTE,
];
const ORGANIZE: &[Binding] = &[
    ("Rename…", "F2", Action::Rename),
    ("Move to…", "Ctrl+M", Action::Move),
];
const TRASH: &[Binding] = &[("Move to Trash…", "Delete", Action::Trash)];

fn groups(entry: Option<&Entry>) -> &'static [&'static [Binding]] {
    match entry {
        Some(e) if e.is_dir => &[FOLDER, PATHS, CREATE, CLIPBOARD, ORGANIZE, TRASH],
        Some(_) => &[FILE, PATHS, CREATE, CLIPBOARD, ORGANIZE, TRASH],
        None => &[CREATE, &[PASTE]],
    }
}

pub(super) struct Menu {
    entry: Option<Entry>,
    actions: Actions<Action>,
}

impl Views {
    pub(super) fn pin_directory(&mut self, cx: &mut Context<Self>) {
        self.follow = Follow::Fixed;
        cx.notify();
    }

    pub(crate) fn follow_directory(
        &mut self,
        path: Result<PathBuf, String>,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        self.cancel_navigation();
        self.notice = None;
        match path {
            Ok(path) => self.follow_path(path, cx),
            Err(error) => self.notice = Some(error),
        }
        cx.notify();
    }

    fn mode_label(&self, mode: Follow) -> String {
        match mode {
            Follow::Fixed => tr("Fixed folder").into(),
            Follow::Active => tr("Active terminal").into(),
            Follow::Session(key) => self
                .terminals
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, id)| msg("Session {}", &[id]))
                .unwrap_or_else(|| tr("Session closed").into()),
        }
    }

    fn modes(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let mut actions = Actions::new(position, vec![]);
        for mode in [Follow::Fixed, Follow::Active]
            .into_iter()
            .chain(self.terminals.iter().map(|(key, _)| Follow::Session(*key)))
        {
            actions
                .push(self.mode_label(mode), "", Some(Action::Follow(mode)))
                .checked = self.follow == mode;
        }
        self.menu = Some(Menu {
            entry: None,
            actions,
        });
        cx.notify();
    }

    pub(super) fn entry_menu(
        &mut self,
        entry: Option<Entry>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if let Some(item) = &entry {
            self.selection = Some(item.path.clone());
        }
        let mut actions = Actions::wide(position);
        for (group, &items) in groups(entry.as_ref()).iter().enumerate() {
            for (i, &(label, shortcut, action)) in items.iter().enumerate() {
                let enabled = !matches!(action, Action::Paste) || self.clipboard.is_some();
                if entry.is_none() && !enabled {
                    continue;
                }
                let row = actions.push(tr(label), shortcut, enabled.then_some(action));
                row.divider = group > 0 && i == 0;
                row.danger = matches!(action, Action::Trash);
            }
        }
        self.menu = Some(Menu { entry, actions });
        cx.notify();
    }

    pub(crate) fn files_menu_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(menu) = &mut self.menu else {
            return false;
        };
        if let Some(action) = menu.actions.key(e, cx) {
            self.menu_command(action, w, cx);
        } else {
            cx.notify();
        }
        true
    }

    fn menu_command(&mut self, action: Option<Action>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        cx.notify();
        if let Some(action) = action {
            self.apply(action, menu.entry, w, cx);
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
        if plain
            && !matches!(
                key,
                "up" | "down" | "home" | "end" | "enter" | "f2" | "delete"
            )
        {
            return false;
        }
        let selected = self
            .tree
            .iter()
            .position(|(_, item)| Some(&item.path) == self.selection.as_ref());
        if plain && !self.tree.is_empty() {
            let last = self.tree.len() - 1;
            let index = match key {
                "up" => Some(selected.map_or(last, |i| i.saturating_sub(1))),
                "down" => Some(selected.map_or(0, |i| (i + 1).min(last))),
                "home" => Some(0),
                "end" => Some(last),
                _ => None,
            };
            if let Some(index) = index {
                self.selection = Some(self.tree[index].1.path.clone());
                self.tree_scroll
                    .scroll_to_item(index, gpui::ScrollStrategy::Nearest);
                cx.notify();
                return true;
            }
        }
        let entry = selected.map(|i| &self.tree[i].1);
        let Some(&(_, _, action)) = groups(entry)
            .iter()
            .flat_map(|group| group.iter())
            .find(|(_, key, _)| matches_shortcut(e, key, cx))
        else {
            return false;
        };
        if !e.is_held && (!matches!(action, Action::Paste) || self.clipboard.is_some()) {
            self.apply(action, entry.cloned(), w, cx);
        }
        true
    }

    fn apply(
        &mut self,
        action: Action,
        entry: Option<Entry>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.notice = None;
        cx.notify();
        match (action, entry) {
            (Action::Follow(mode), _) => {
                self.cancel_navigation();
                self.follow = mode;
                self.restore_address(cx);
            }
            (Action::Paste | Action::Create(_), target) => {
                let parent = match target {
                    Some(item) if item.is_dir => item.path,
                    Some(item) => item.path.parent().unwrap().to_owned(),
                    None => self.root.clone(),
                };
                if let Action::Create(is_dir) = action {
                    self.start_create(parent, is_dir, w, cx);
                } else if let Some(clip) = self.clipboard.clone() {
                    self.change_entry(
                        clip.entry,
                        Change::Transfer(clip.transfer, parent),
                        None,
                        cx,
                    );
                }
            }
            (_, None) => unreachable!("only creation and paste target the root folder"),
            (Action::CopyPath | Action::CopyRelative | Action::CopyName, Some(item)) => {
                let path = item.path;
                let value = match action {
                    Action::CopyName => path.file_name().unwrap(),
                    Action::CopyRelative => {
                        path.strip_prefix(&self.root).unwrap_or(&path).as_os_str()
                    }
                    _ => path.as_os_str(),
                };
                match value.to_str() {
                    Some(s) => cx.write_to_clipboard(ClipboardItem::new_string(s.into())),
                    None => self.notice = Some(tr("Cannot copy a non-UTF-8 path.").into()),
                }
            }
            (Action::Move, Some(item)) => {
                self.ask_change(item, super::navigation::Operation::Move, w, cx)
            }
            (Action::Rename, Some(item)) => {
                self.ask_change(item, super::navigation::Operation::Rename, w, cx)
            }
            (Action::Trash, Some(item)) => {
                self.ask_change(item, super::navigation::Operation::Trash, w, cx)
            }
            (Action::Store(transfer), Some(entry)) => {
                self.clipboard = Some(Clip { entry, transfer })
            }
            (Action::Cd, Some(item)) => cx.emit(Cd(item.path)),
            (Action::Open, Some(item)) => {
                if item.is_dir {
                    self.navigate(item.path, cx)
                } else {
                    self.open_file(item.path, cx)
                }
            }
            (Action::External | Action::Reveal, Some(item)) => {
                let mut path = item.path;
                if matches!(action, Action::Reveal) {
                    path.pop();
                }
                let job =
                    cx.background_spawn(async move { crate::platform::files::open_default(&path) });
                cx.spawn(async move |this, cx| {
                    if let Err(e) = job.await {
                        let _ = this.update(cx, |v, cx| {
                            v.notice = Some(msg("Check the default app and GIO. {}", &[&e]));
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
        }
    }

    pub(super) fn browser_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let bar = strip(ui, cx)
            .h(px(32.))
            .child(
                div()
                    .id("files-follow")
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
                    .tooltip(tip(tr("Choose which terminal to follow")))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(self.mode_label(self.follow)),
                    )
                    .child(super::chevron(true, ui.muted))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            v.modes(e.position, cx);
                        }),
                    ),
            )
            .child(tool("Create", crate::icon!("plus", 16.), ui).on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &gpui::MouseDownEvent, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    v.entry_menu(None, e.position, cx);
                }),
            ))
            .when(self.dirs.len() > 1, |b| {
                b.child(
                    tool(
                        "Collapse all folders",
                        crate::icon!("chevrons-down-up", 16.),
                        ui,
                    )
                    .on_click(cx.listener(|v, _, _, cx| v.collapse_folders(cx))),
                )
            })
            .child(
                tool("Refresh", crate::icon!("rotate-cw", 16.), ui).on_click(cx.listener(
                    |v, _, _, cx| {
                        v.notice = None;
                        v.refresh(Kind::Files, cx);
                    },
                )),
            );
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(bar)
            .child(self.navigation_bar(ui, cx))
            .when_some(self.menu.as_ref(), |d, m| {
                d.child(m.actions.render(cx, Self::menu_command))
            })
    }
}

pub(super) fn tool(label: &'static str, icon: gpui::Div, ui: UiColors) -> Stateful<Div> {
    div()
        .id(label)
        .role(gpui::Role::Button)
        .aria_label(tr(label))
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_color(rgb(ui.text))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(ui.hover)))
        .tooltip(tip(tr(label)))
        .child(icon)
}
