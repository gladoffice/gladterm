//! Commands act on the captured entry, even if a directory refresh reorders the tree.
use super::transfer::{Change, Clip, Transfer};
use super::*;
use gpui::{Pixels, Point, Window, anchored, deferred};

#[derive(Clone)]
enum Action {
    Follow(Follow),
    Folder,
    Cd,
    Editor,
    External(PathBuf),
    Create(PathBuf, bool),
    Copy(PathBuf),
    Move(Entry),
    Rename(Entry),
    Trash(Entry),
    Store(Clip),
    Paste(PathBuf),
}

pub(super) struct Menu {
    position: Point<Pixels>,
    path: PathBuf,
    items: Vec<(String, Action)>,
    cursor: Option<usize>,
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
        let items = [Follow::Fixed, Follow::Active]
            .into_iter()
            .chain(self.terminals.iter().map(|(key, _)| Follow::Session(*key)))
            .map(|mode| (self.mode_label(mode), Action::Follow(mode)))
            .collect();
        self.menu = Some(Menu {
            position,
            path: PathBuf::new(),
            items,
            cursor: None,
        });
        cx.notify();
    }

    fn new_items(parent: &Path) -> [(&'static str, Action); 2] {
        [
            ("New file", Action::Create(parent.into(), false)),
            ("New folder", Action::Create(parent.into(), true)),
        ]
    }

    fn root_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let mut items = Self::new_items(&self.root)
            .into_iter()
            .map(|(s, a)| (tr(s).into(), a))
            .collect::<Vec<_>>();
        if self.clipboard.is_some() {
            items.push((tr("Paste").into(), Action::Paste(self.root.clone())));
        }
        self.menu = Some(Menu {
            position,
            path: self.root.clone(),
            items,
            cursor: None,
        });
        cx.notify();
    }

    pub(super) fn entry_menu(
        &mut self,
        entry: Entry,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let path = entry.path.clone();
        self.selection = Some(path.clone());
        let mut items = if entry.is_dir {
            vec![
                ("Open folder", Action::Folder),
                ("Change terminal directory", Action::Cd),
            ]
        } else {
            vec![("Open in Editor", Action::Editor)]
        };
        items.extend([
            ("Open with default app", Action::External(path.clone())),
            ("Copy path", Action::Copy(path.clone())),
            (
                "Copy relative path",
                Action::Copy(path.strip_prefix(&self.root).unwrap_or(&path).to_owned()),
            ),
            ("Copy name", Action::Copy(path.file_name().unwrap().into())),
            (
                "Open containing folder",
                Action::External(path.parent().unwrap().into()),
            ),
        ]);
        let parent = if entry.is_dir {
            path.as_path()
        } else {
            path.parent().unwrap()
        };
        items.extend(Self::new_items(parent));
        items.extend([
            ("Move to…", Action::Move(entry.clone())),
            (
                "Copy",
                Action::Store(Clip {
                    entry: entry.clone(),
                    transfer: Transfer::Copy,
                }),
            ),
            (
                "Cut",
                Action::Store(Clip {
                    entry: entry.clone(),
                    transfer: Transfer::Move,
                }),
            ),
            ("Paste", Action::Paste(parent.into())),
            ("Rename…", Action::Rename(entry.clone())),
            ("Move to Trash…", Action::Trash(entry)),
        ]);
        self.menu = Some(Menu {
            position,
            path,
            items: items.into_iter().map(|(s, a)| (tr(s).into(), a)).collect(),
            cursor: None,
        });
        cx.notify();
    }

    pub(crate) fn files_menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub(crate) fn files_menu_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else { return };
        let n = menu.items.len();
        match key {
            "escape" => self.menu = None,
            "up" => menu.cursor = Some((menu.cursor.unwrap_or(0) + n - 1) % n),
            "down" => menu.cursor = Some(menu.cursor.map_or(0, |i| (i + 1) % n)),
            "enter" => {
                if let Some(i) = menu.cursor {
                    return self.apply(i, w, cx);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    fn apply(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(mut menu) = self.menu.take() else {
            return;
        };
        self.notice = None;
        cx.notify();
        match menu.items.swap_remove(i).1 {
            Action::Follow(mode) => {
                self.cancel_navigation();
                self.follow = mode;
                self.restore_address(cx);
            }
            Action::Copy(path) => match path.to_str() {
                Some(s) => cx.write_to_clipboard(ClipboardItem::new_string(s.into())),
                None => self.notice = Some(tr("Cannot copy a non-UTF-8 path.").into()),
            },
            Action::Move(item) => self.start_move(item, w, cx),
            Action::Rename(item) => self.start_rename(item, w, cx),
            Action::Trash(item) => self.start_trash(item, cx),
            Action::Store(clip) => self.clipboard = Some(clip),
            Action::Paste(folder) => {
                if let Some(clip) = self.clipboard.clone() {
                    self.change_entry(clip.entry, Change::Transfer(clip.transfer, folder), cx);
                }
            }
            Action::Cd => cx.emit(Cd(menu.path)),
            Action::Editor => self.open_file(menu.path, cx),
            Action::Folder => self.navigate(menu.path, cx),
            Action::Create(parent, is_dir) => self.start_create(parent, is_dir, w, cx),
            Action::External(path) => {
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

    fn popup(&self, menu: &Menu, ui: UiColors, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut panel = crate::context_menu::popup(cx)
            .id("files-menu")
            .occlude()
            .w(px(272.))
            .max_h(px(440.))
            .overflow_y_scroll()
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.menu = None;
                cx.notify();
            }));
        for (i, (label, action)) in menu.items.iter().enumerate() {
            let checked = matches!(action,Action::Follow(f) if self.follow==*f);
            let disabled = matches!(action, Action::Paste(_)) && self.clipboard.is_none();
            panel = panel.child(
                div()
                    .id(("files-action", i))
                    .flex_none()
                    .h(px(30.))
                    .rounded_md()
                    .flex()
                    .items_center()
                    .px_3()
                    .cursor_pointer()
                    .when(menu.cursor == Some(i), |r| r.bg(rgb(ui.selected)))
                    .hover(move |r| r.bg(rgb(ui.hover)))
                    .when(matches!(action, Action::Trash(_)), |r| {
                        r.text_color(rgb(ui.error))
                    })
                    .when(disabled, |r| r.opacity(0.45).cursor_default())
                    .child(div().flex_1().truncate().child(label.clone()))
                    .when_some(
                        match action {
                            Action::Move(_) => Some(crate::icon!("folder-input", 15.)),
                            Action::Store(clip) if clip.transfer == Transfer::Copy => {
                                Some(crate::icon!("copy", 15.))
                            }
                            Action::Store(_) => Some(crate::icon!("scissors", 15.)),
                            Action::Paste(_) => Some(crate::icon!("clipboard-paste", 15.)),
                            Action::Trash(_) => Some(crate::icon!("trash", 15.)),
                            _ => None,
                        },
                        |r, icon| r.child(icon),
                    )
                    .when(checked, |r| r.child(crate::icon!("check", 16.)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .when(!disabled, |r| {
                        r.on_click(cx.listener(move |v, _, w, cx| v.apply(i, w, cx)))
                    }),
            );
        }
        deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(6.))
                .child(crate::scrollbar::Panel(panel)),
        )
        .priority(2)
    }

    pub(super) fn browser_bar(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        if let Some(form) = self.operation_bar(ui, cx) {
            return form;
        }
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
                    v.root_menu(e.position, cx);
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
            .when_some(self.menu.as_ref(), |d, m| d.child(self.popup(m, ui, cx)))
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
