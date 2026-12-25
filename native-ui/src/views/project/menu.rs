//! The button before the path of Files, Git and Search, and the menu that both
//! open. It offers the terminals to follow and the folders to go to.
use super::{Choice, SHOWN, origin, recent, short_path};
use crate::{
    context_menu::Actions,
    i18n::{shortcut, tr},
    platform::{process::working_directory, shortcuts::words, ssh::mounts},
    tabs::session_title,
    theme::Theme,
    views::{Follow, filename, instances},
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
    /// What had the keyboard before.
    pub before: Option<FocusHandle>,
    /// The path in the field. Another one means that the user types.
    pub text: String,
    _load: Task<()>,
    _origins: Subscription,
}

/// Choosing a checked row again stays in the folder.
pub(crate) fn check(
    actions: &mut Actions<Choice>,
    label: impl Into<SharedString>,
    shortcut: &'static str,
    choice: Choice,
    checked: bool,
) {
    let choice = if checked {
        Choice::Follow(Follow::Fixed)
    } else {
        choice
    };
    actions.push(label, shortcut, Some(choice)).checked = checked;
}

fn row(path: &Path, home: Option<&Path>, cx: &App) -> String {
    let parts = [
        Some(filename(path)),
        origin::text(path, cx),
        Some(short_path(path, home)),
    ];
    // The path comes last, as it can be cut.
    parts.into_iter().flatten().collect::<Vec<_>>().join(GAP)
}

const GAP: &str = "  ·  ";

struct Terminal {
    source: Follow,
    name: Option<String>,
    id: u64,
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
        name: e.name,
        id: e.id,
        folder: (e.current.map(PathBuf::from))
            // An older service does not tell the current folder.
            .or_else(|| working_directory(e.pid).ok())
            .or_else(|| e.directory.map(PathBuf::from)),
    });
    Some(terminals.collect())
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
        check(&mut actions, label, "", Choice::Follow(active), checked);
        if own_rows {
            actions.divide();
        }
        actions.push(tr("Choose folder…"), "", Some(Choice::Pick));
        // Read everything once, when the menu opens. Closing it drops the task.
        let read = cx.background_spawn(async move {
            let terminals = match socket {
                Some(socket) => terminals(socket).await,
                None => Some(Vec::new()),
            };
            let mounts = files.map(|root| (root, mounts::folders()));
            (terminals, mounts)
        });
        let load = cx.spawn(async move |this, cx| {
            let (terminals, mounts) = read.await;
            let _ = this.update(cx, |view, cx| {
                if let Some(menu) = find(view) {
                    menu.fill(follow, terminals, mounts, cx);
                    cx.notify();
                }
            });
        });
        let origins = cx.observe_global::<origin::Origins>(move |view, cx| {
            if let Some(menu) = find(view) {
                let home = std::env::home_dir();
                menu.actions.rename(|choice| match choice {
                    Choice::Folder(path) if origin::text(path, cx).is_some() => {
                        Some(row(path, home.as_deref(), cx))
                    }
                    _ => None,
                });
                cx.notify();
            }
        });
        Self {
            actions,
            before: None,
            text: String::new(),
            _load: load,
            _origins: origins,
        }
    }

    fn fill(
        &mut self,
        follow: Follow,
        terminals: Option<Vec<Terminal>>,
        mounts: Option<(PathBuf, Vec<mounts::Mount>)>,
        cx: &mut App,
    ) {
        let home = std::env::home_dir();
        let home = home.as_deref();
        let mut open = Vec::new();
        let actions = &mut self.actions;
        let title = |actions: &mut Actions<Choice>, text| {
            actions.push(tr(text), "", None).divider = true;
        };
        match terminals {
            None => title(actions, "Connection lost. Check the session list."),
            Some(terminals) => {
                if !terminals.is_empty() {
                    title(actions, "Open terminals");
                }
                for terminal in terminals {
                    let name = terminal.name.unwrap_or_else(|| session_title(terminal.id));
                    let folder = terminal.folder.as_ref();
                    let folder = folder.map(|path| short_path(path, home));
                    let label = [Some(name), folder].into_iter().flatten();
                    let label = label.collect::<Vec<_>>().join(GAP);
                    let checked = terminal.source == follow;
                    check(actions, label, "", Choice::Follow(terminal.source), checked);
                    open.extend(terminal.folder);
                }
            }
        }
        if let Some((root, mounts)) = mounts.filter(|(_, mounts)| !mounts.is_empty()) {
            title(actions, "Mounted remote folders");
            for mount in mounts {
                let checked = follow == Follow::Fixed && mount.path == root;
                let choice = Some(Choice::Folder(mount.path));
                actions.push(mount.label, mount.protocol, choice).checked = checked;
            }
        }
        let mut others = recent(cx);
        others.retain(|path| !open.contains(path));
        others.truncate(SHOWN);
        if others.is_empty() {
            return;
        }
        title(
            actions,
            if open.is_empty() {
                "Recent projects"
            } else {
                "Other recent projects"
            },
        );
        for path in &others {
            let label = row(path, home, cx);
            actions.push(label, "", Some(Choice::Folder(path.clone())));
        }
        origin::learn(others, cx);
    }

    /// The arrow keys go into the list. Only there do other keys choose.
    /// Without a result the key belongs to the field, and one that also leaves
    /// the field closes the menu. The caller keeps the keys of an input method
    /// away.
    pub fn key(open: &mut Option<Self>, e: &KeyDownEvent) -> Option<Option<Choice>> {
        let menu = open.as_mut()?;
        let key = e.keystroke.key.as_str();
        let entered = menu.actions.entered();
        let plain = e.keystroke.modifiers == Modifiers::default();
        if key == "tab" || plain && key == "enter" && !entered {
            *open = None;
            return None;
        }
        let list = matches!(key, "escape" | "up" | "down")
            || entered && matches!(key, "enter" | "home" | "end");
        if !plain || !list {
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
        self.actions.render_beside(row.get(), cx, apply)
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
        .h(px(26.))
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
