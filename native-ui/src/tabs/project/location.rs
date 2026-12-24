//! What to search: the conversation in Chat, every project, a fixed folder or
//! the working folder of a running local PTY.
use super::{Scope, Search, SearchWindow, Section};
use crate::{
    context_menu::Actions,
    i18n::{shortcut, tr},
    tabs::tip,
    theme::Theme,
    views::{Follow, Views},
    wire::{FolderSource, SessionList},
};
use gpui::{
    App, Context, Div, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, PathPromptOptions,
    Pixels, Point, Task, Window, div, point, prelude::*, px, rgb,
};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Location {
    pub(super) source: Follow,
    assigned: Option<String>,
    following: Option<Task<()>>,
    picker: Option<Task<()>>,
    menu: Option<Menu>,
    pub(super) error: Option<String>,
    /// Followed as soon as the search is in a folder.
    pub(super) waiting: Option<Follow>,
}

#[derive(Clone)]
enum Place {
    Conversation,
    All,
    Folder(Follow),
}

struct Menu {
    actions: Actions<Place>,
    _load: Option<Task<()>>,
}

impl Location {
    pub(super) fn waiting(source: Option<Follow>) -> Self {
        Self {
            waiting: source,
            ..Self::default()
        }
    }

    /// Whether the program put this folder in the field.
    pub(super) fn assigned(&self, text: &str) -> bool {
        self.assigned.as_deref() == Some(text)
    }

    /// Whether the user chose this folder instead of a terminal.
    pub(super) fn edited(&mut self, text: &str) -> bool {
        // A user edit pins the typed path. Updating a followed path goes through
        // the same Draft observer, and must leave the subscription intact.
        if !self.assigned(text) {
            *self = Self::default();
        }
        self.source == Follow::Fixed
    }
}

impl Search {
    pub(super) fn in_folder(&self) -> bool {
        !self.flags.all && self.current.is_none()
    }

    fn accepts_location(&self) -> bool {
        self.in_folder() && self.can_choose_place()
    }

    fn can_choose_place(&self) -> bool {
        (self.scope == Scope::History || !self.flags.all)
            && self.related.is_none()
            && self.detail.is_none()
            && self.review.is_none()
            && !self.confirm_index
    }

    fn set_location(&mut self, path: String, cx: &mut Context<SearchWindow>) {
        self.location.error = None;
        self.location.assigned = Some(path.clone());
        if self.folder.read(cx).text() != path {
            self.folder.update(cx, |field, cx| field.set_text(path, cx));
            self.refresh(false, cx);
        }
        cx.notify();
    }

    fn pick_location(&mut self, w: &mut Window, cx: &mut Context<SearchWindow>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: Some(tr("Open folder").into()),
        });
        self.location.picker = Some(cx.spawn_in(w, async move |this, cx| {
            let result = picker.await.map_err(anyhow::Error::from).and_then(|r| r);
            let _ = this.update_in(cx, |search, w, cx| {
                let Section::Project(p) = &mut search.section else {
                    return;
                };
                p.location.picker = None;
                if !p.accepts_location() {
                    return;
                }
                match result {
                    Ok(Some(paths)) => {
                        let Some(path) = paths.into_iter().next() else {
                            return;
                        };
                        p.location = Location::default();
                        p.absent = false;
                        if let Ok(path) = path.into_os_string().into_string() {
                            p.set_location(path, cx);
                            w.focus(&p.input.read(cx).focus.clone(), cx);
                        } else {
                            p.location.error = Some(tr("Enter a local folder path.").into());
                        }
                    }
                    Ok(None) => return,
                    Err(error) => {
                        p.location.error =
                            Some(format!("{} {error}", tr("Enter a local folder path.")))
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn location_row(&self, cx: &Context<SearchWindow>) -> Div {
        let ui = Theme::get(cx).ui();
        let source = &self.location.source;
        let folder = self.in_folder();
        // The icon, the text beside it and the full name.
        let (icon, short, label) = if let Some(current) = &self.current {
            let label = format!("{} · {}", tr("Current conversation"), current.label);
            let icon = crate::icon!("bot", 16.);
            (Some(icon), Some(current.label.clone()), label)
        } else if !folder {
            (None, Some(tr("All").to_owned()), tr("All projects").into())
        } else {
            let icon = if *source == Follow::Fixed {
                crate::icon!("pin", 16.)
            } else {
                crate::icon!("terminal", 16.)
            };
            let number = match source {
                Follow::Session { id, .. } => Some(id.to_string()),
                _ => None,
            };
            (Some(icon), number, Views::mode_label(source))
        };
        let button = |id: &'static str, text: String| {
            crate::button::button(id, text.clone())
                .flex()
                .items_center()
                .flex_none()
                .h(px(26.))
                .rounded_md()
                .px_1()
                .text_color(rgb(ui.muted))
                .hover(move |s| s.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                .when(self.location.menu.is_none(), |s| s.tooltip(tip(text)))
        };
        let row = div()
            .flex()
            .gap_1()
            .items_center()
            .when(folder, |row| {
                row.child(
                    button("pick-project-folder", tr("Open folder").into())
                        .child(crate::icon!("folder-open", 16.))
                        .on_click(cx.listener(|search, _, w, cx| {
                            if let Section::Project(p) = &mut search.section
                                && !p.composing(cx)
                            {
                                p.pick_location(w, cx);
                            }
                        })),
                )
            })
            .child(
                button("project-folder-source", label)
                    .bg(rgb(ui.control))
                    .min_w_0()
                    .children(icon)
                    .children(short.map(|text| div().truncate().child(text)))
                    .child(crate::icon!("chevron-down", 14.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|search, e: &MouseDownEvent, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            search.location_menu(e.position, cx);
                        }),
                    ),
            )
            .when(folder, |row| {
                row.child(div().min_w_0().flex_1().child(self.folder.clone()))
            });
        div()
            .flex()
            .flex_col()
            .child(row)
            .when_some(self.location.error.as_ref(), |s, error| {
                s.child(div().text_color(rgb(ui.warning)).child(error.clone()))
            })
            .when_some(self.location.menu.as_ref(), |s, menu| {
                s.child(menu.actions.render(cx, SearchWindow::choose_location))
            })
    }
}

impl SearchWindow {
    fn search_socket(&self, cx: &App) -> Option<String> {
        let tabs = self.main.read(cx).ok()?;
        (tabs.launchers.is_some() && tabs.primary.host().is_none())
            .then(|| tabs.primary.path().to_owned())
    }

    fn location_menu(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let socket = self.search_socket(cx);
        let chat = self.active_chat(cx);
        let Section::Project(p) = &mut self.section else {
            return;
        };
        if !p.can_choose_place() || p.composing(cx) {
            return;
        }
        let mut actions = Actions::wide(pos);
        let history = p.scope == Scope::History;
        if history {
            if let Some((page, _)) = chat {
                actions
                    .push(tr("Current conversation"), "", Some(Place::Conversation))
                    .checked = p.follows(page.entity_id());
            }
            actions
                .push(tr("All projects"), shortcut("Alt+A"), Some(Place::All))
                .checked = p.flags.all;
        }
        for source in [Follow::Fixed, Follow::Active] {
            let checked = p.in_folder() && p.location.source == source;
            let item = actions.push(
                Views::mode_label(&source),
                "",
                Some(Place::Folder(source.clone())),
            );
            item.checked = checked;
            item.divider = history && source == Follow::Fixed;
        }
        let load = socket.map(|socket| {
            let list = cx.background_spawn(async move { SessionList::brief(&socket).await });
            cx.spawn(async move |this, cx| {
                let result = list.await;
                let _ = this.update(cx, |search, cx| {
                    let Section::Project(p) = &mut search.section else {
                        return;
                    };
                    let Some(menu) = &mut p.location.menu else {
                        return;
                    };
                    match result {
                        Ok(list) => {
                            let instance = gpui::SharedString::from(list.instance);
                            for e in list.entries.into_iter().filter(|e| e.exit.is_none()) {
                                let mode = Follow::Session {
                                    instance: instance.clone(),
                                    id: e.id,
                                };
                                let mut label = Views::mode_label(&mode);
                                if let Some(name) = e.name {
                                    label.push_str(" · ");
                                    label.push_str(&name);
                                }
                                let checked = p.location.source == mode;
                                menu.actions
                                    .push(label, "", Some(Place::Folder(mode)))
                                    .checked = checked;
                            }
                        }
                        Err(_) => {
                            menu.actions.push(
                                tr("Connection lost. Check the session list."),
                                "",
                                None,
                            );
                        }
                    }
                    cx.notify();
                });
            })
        });
        p.location.menu = Some(Menu {
            actions,
            _load: load,
        });
        cx.notify();
    }

    pub(super) fn location_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Section::Project(p) = &mut self.section else {
            return false;
        };
        if let Some(menu) = &mut p.location.menu {
            if let Some(command) = menu.actions.key(e) {
                self.choose_location(command, w, cx);
            } else {
                cx.notify();
            }
            return true;
        }
        if e.keystroke.modifiers == Modifiers::alt()
            && e.keystroke.key == "down"
            && p.can_choose_place()
            && !p.composing(cx)
        {
            let size = w.viewport_size();
            self.location_menu(point(size.width * 0.5 - px(175.), size.height * 0.4), cx);
            return true;
        }
        false
    }

    fn choose_location(&mut self, place: Option<Place>, w: &mut Window, cx: &mut Context<Self>) {
        let Section::Project(p) = &mut self.section else {
            return;
        };
        p.location.menu = None;
        cx.notify();
        let Some(place) = place else { return };
        w.focus(&p.input.read(cx).focus.clone(), cx);
        let source = match place {
            Place::Conversation => {
                self.search_current(cx);
                return;
            }
            Place::All => return p.search_all(true, cx),
            Place::Folder(source) => source,
        };
        if !p.in_folder() {
            p.search_all(false, cx);
        }
        p.absent = false;
        self.follow(source, false, cx);
    }

    /// Follow the remembered terminal once the folder is in use.
    pub(in crate::tabs) fn follow_waiting(&mut self, cx: &mut Context<Self>) {
        if let Section::Project(p) = &mut self.section
            && p.in_folder()
            && let Some(source) = p.location.waiting.take()
        {
            self.follow(source, true, cx);
        }
    }

    /// Use the folder of a terminal. A remembered session can be gone by now, so
    /// the active terminal takes its place.
    fn follow(&mut self, source: Follow, remembered: bool, cx: &mut Context<Self>) {
        let active = self
            .main
            .read(cx)
            .ok()
            .and_then(|tabs| tabs.file_terminal())
            .map(|(_, p)| p.read(cx))
            .filter(|p| p.route.host().is_none())
            .map(|p| Follow::session(&p.view));
        let socket = self.search_socket(cx);
        let Section::Project(p) = &mut self.section else {
            return;
        };
        p.location = Location::default();
        cx.notify();
        if source == Follow::Fixed {
            return;
        }
        let mut replace = remembered && source != Follow::Active;
        let target = if source == Follow::Active {
            active
        } else {
            Some(source.clone())
        };
        let (Some(socket), Some(Follow::Session { instance, id })) = (socket, target) else {
            p.location.error = Some(tr("Choose a local terminal to follow.").into());
            return;
        };
        p.location.source = source;
        p.location.following = Some(cx.spawn(async move |this, cx| {
            if let Ok(mut reader) = FolderSource::open(&socket, &instance, id).await {
                while let Ok(group) = reader.group().await {
                    replace = false;
                    let path = cx.background_spawn(async move {
                        let path = crate::platform::process::working_directory(group?).ok()?;
                        path.into_os_string().into_string().ok()
                    }).await;
                    let _ = this.update(cx, |search, cx| {
                        let Section::Project(p) = &mut search.section else { return };
                        if !p.accepts_location() || p.composing(cx) || p.indexing.is_some() || p.reading.is_some() { return; }
                        if let Some(path) = path {
                            if p.location.assigned.as_ref() != Some(&path) || p.location.error.is_some() {
                                p.set_location(path, cx);
                            }
                        } else if p.location.error.is_none() {
                            p.location.error = Some(tr("Cannot read the working folder. Choose a running local terminal.").into());
                            cx.notify();
                        }
                    });
                    async_io::Timer::after(Duration::from_secs(1)).await;
                }
            }
            let _ = this.update(cx, |search, cx| {
                if replace {
                    search.follow(Follow::Active, true, cx);
                } else if let Section::Project(p) = &mut search.section {
                    p.location.source = Follow::Closed;
                    p.location.error = Some(tr("Choose a local terminal to follow.").into());
                    cx.notify();
                }
            });
        }));
    }
}
