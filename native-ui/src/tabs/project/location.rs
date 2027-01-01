//! What to search: the conversation in Chat, every project, a fixed folder or
//! the working folder of a running local PTY.
use super::{Scope, Search, SearchWindow, Section};
use crate::{
    chat_view::TextEdit,
    context_menu::Actions,
    i18n::{shortcut, tr},
    theme::Theme,
    views::{
        self, Follow, Views,
        bookmarks::{self, List},
        project::{
            Choice,
            menu::{self, FolderMenu},
            remember_readable,
        },
    },
    wire::FolderSource,
};
use gpui::{
    App, Context, Div, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, Task, Window, div,
    prelude::*, rgb,
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Default)]
pub(super) struct Location {
    pub(super) source: Follow,
    /// The path that the program put into the field.
    pub(super) assigned: Option<String>,
    following: Option<Task<()>>,
    picker: Option<Task<()>>,
    pub(super) menu: Option<FolderMenu>,
    pub(super) error: Option<String>,
    /// Followed as soon as the search is in a folder.
    pub(super) waiting: Option<Follow>,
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

    /// What the field says, read like the address of Files.
    pub(super) fn typed<'a>(&self, text: &'a str) -> &'a Path {
        views::typed(text, self.assigned.as_deref().unwrap_or_default())
    }

    /// The folder in the field. Nothing there is relative to another folder.
    pub(super) fn folder(&self, text: &str) -> PathBuf {
        views::resolve(Path::new(""), self.typed(text)).unwrap_or_default()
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

    pub(super) fn can_choose_place(&self) -> bool {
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

    fn pick_location(&mut self, cx: &mut Context<SearchWindow>) {
        let picker = menu::pick(cx);
        self.location.picker = Some(cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |search, cx| {
                let Section::Project(p) = &mut search.section else {
                    return;
                };
                p.location.picker = None;
                match result {
                    Ok(Some(path)) if p.can_choose_place() => p.go_to(path, cx),
                    Ok(_) => return,
                    Err(error) => {
                        p.location.error =
                            Some(format!("{} {error}", tr("Enter a local folder path.")))
                    }
                }
                cx.notify();
            });
        }));
    }

    /// Search a folder and follow nothing.
    fn go_to(&mut self, path: PathBuf, cx: &mut Context<SearchWindow>) {
        self.leave_projects(cx);
        self.location = Location::default();
        match path.into_os_string().into_string() {
            Ok(path) => {
                remember_readable(PathBuf::from(&path), cx);
                self.set_location(path, cx);
            }
            Err(_) => self.location.error = Some(tr("Enter a local folder path.").into()),
        }
    }

    /// Remember the folder that the user searches. While a path is typed, the
    /// folders on the way to it are searched too, so call this only later.
    pub(super) fn remember_folder(&self, cx: &mut App) {
        let place = &self.location;
        if self.in_folder()
            && self.related.is_none()
            && place.source == Follow::Fixed
            && place.waiting.is_none()
            && place.error.is_none()
            && self.root.is_absolute()
        {
            remember_readable(self.root.clone(), cx);
        }
    }

    /// Return to the last folder.
    fn leave_projects(&mut self, cx: &mut Context<SearchWindow>) {
        self.absent = false;
        if !self.in_folder() {
            self.search_all(false, cx);
        }
    }

    pub(super) fn location_row(&self, cx: &Context<SearchWindow>) -> Div {
        let ui = Theme::get(cx).ui();
        let folder = self.in_folder();
        // The icon, the text beside it and the full name.
        let (icon, short, label) = if let Some(current) = &self.current {
            let label = format!("{} · {}", tr("Current conversation"), current.label);
            let icon = crate::icon!("bot", 16.);
            (Some(icon), Some(current.label.clone()), label)
        } else if !folder {
            (None, Some(tr("All").to_owned()), tr("All projects").into())
        } else {
            let source = &self.location.source;
            let (icon, number) = menu::source(source, cx);
            let label = format!("{}    {}", Views::mode_label(source), shortcut("Ctrl+L"));
            (Some(icon), number, label)
        };
        let open = self.location.menu.is_some();
        let button =
            menu::source_button(icon, short, &label, open, cx, SearchWindow::toggle_places)
                // Without a path it fills the row.
                .map(|s| if folder { s.flex_none() } else { s.flex_1() })
                .map(|s| crate::button::first_stop(s, &self.source, cx));
        let path = folder.then(|| {
            div()
                .min_w_0()
                .flex_1()
                .capture_any_mouse_down(cx.listener(|search, e: &MouseDownEvent, _, cx| {
                    if e.button == MouseButton::Left {
                        search.location_menu(cx);
                    }
                }))
                .child(self.folder.clone())
        });
        div()
            .flex()
            .flex_col()
            .child(menu::folder_row(&self.row, open, button, path))
            .when_some(self.location.error.as_ref(), |s, error| {
                s.child(
                    div()
                        .text_color(rgb(ui.warning))
                        .child(crate::speech::news(error.clone())),
                )
            })
            .when_some(self.location.menu.as_ref(), |s, menu| {
                s.child(menu.render(&self.row, cx, SearchWindow::choose_location))
            })
    }
}

impl SearchWindow {
    fn folder_menu(&mut self) -> Option<&mut FolderMenu> {
        match &mut self.section {
            Section::Project(p) => p.location.menu.as_mut(),
            _ => None,
        }
    }

    fn search_socket(&self, cx: &App) -> Option<String> {
        let tabs = self.main.read(cx).ok()?;
        (tabs.launchers.is_some() && tabs.primary.host().is_none())
            .then(|| tabs.primary.path().to_owned())
    }

    fn toggle_places(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.folder_menu().is_some() {
            self.choose_location(None, w, cx);
        } else {
            self.open_places(w, cx);
        }
    }

    /// Open the menu. The path gets the keyboard, so that the user can also type.
    fn open_places(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Section::Project(p) = &self.section
            && p.in_folder()
            && !p.composing(cx)
        {
            w.focus(&p.folder.read(cx).focus.clone(), cx);
            p.folder
                .update(cx, |field, cx| field.edit(TextEdit::SelectAll, w, cx));
        }
        self.location_menu(cx);
    }

    /// Go to the path, also from all projects and the current conversation.
    pub(super) fn edit_location(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Section::Project(p) = &mut self.section
            && !p.in_folder()
        {
            p.leave_projects(cx);
            self.follow_waiting(cx);
        }
        self.open_places(w, cx);
    }

    fn location_menu(&mut self, cx: &mut Context<Self>) {
        let socket = self.search_socket(cx);
        let chat = self.active_chat(cx);
        let Section::Project(p) = &mut self.section else {
            return;
        };
        if p.location.menu.is_some() || !p.can_choose_place() || p.composing(cx) {
            return;
        }
        let mut actions = Actions::wide(Default::default());
        if p.scope == Scope::History {
            let (all, key) = (p.flags.all, shortcut("Alt+A"));
            menu::check(&mut actions, tr("All"), key, Choice::All, all);
            if let Some((page, _)) = chat {
                let label = tr("Current conversation");
                let checked = p.follows(page.entity_id());
                menu::check(&mut actions, label, "", Choice::Conversation, checked);
            }
        }
        let follow = if p.in_folder() {
            p.location.source.clone()
        } else {
            Follow::Fixed
        };
        p.location.menu = Some(FolderMenu::open(
            actions,
            follow,
            socket,
            None,
            Self::folder_menu,
            cx,
        ));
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
        if p.composing(cx) {
            return false;
        }
        if p.location.menu.is_some() {
            cx.notify();
            let Some(choice) = FolderMenu::key(&mut p.location.menu, e) else {
                return false;
            };
            if choice.is_some() {
                self.choose_location(choice, w, cx);
            }
            return true;
        }
        let opens = e.keystroke.modifiers == Modifiers::alt()
            && e.keystroke.key == "down"
            && p.can_choose_place();
        if opens {
            self.open_places(w, cx);
        }
        opens
    }

    fn choose_location(&mut self, choice: Option<Choice>, w: &mut Window, cx: &mut Context<Self>) {
        let keep = matches!(&choice, Some(Choice::Bookmark(_, edit)) if !edit.asks());
        let Section::Project(p) = &mut self.section else {
            return;
        };
        if !keep {
            p.location.menu = None;
        }
        cx.notify();
        let Some(choice) = choice else { return };
        if !keep {
            w.focus(&p.input.read(cx).focus.clone(), cx);
        }
        match choice {
            Choice::Bookmark(path, edit) => {
                bookmarks::edit(List::Folders, path, edit, Self::bookmark_failed, w, cx);
            }
            Choice::All => p.search_all(true, cx),
            Choice::Conversation => self.search_current(cx),
            Choice::Pick => p.pick_location(cx),
            Choice::Folder(path) => p.go_to(path, cx),
            // Without All or the conversation the last folder is back.
            Choice::Follow(Follow::Fixed) if !p.in_folder() => {
                p.leave_projects(cx);
                self.follow_waiting(cx);
            }
            Choice::Follow(source) => {
                p.leave_projects(cx);
                self.follow(source, false, cx);
            }
        }
    }

    fn bookmark_failed(&mut self, error: String) {
        if let Section::Project(p) = &mut self.section {
            p.location.error = Some(error);
        }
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
                        if !p.in_folder() || !p.can_choose_place() || p.composing(cx) || p.indexing.is_some() || p.reading.is_some() { return; }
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

#[test]
fn a_folder_reads_like_the_address_of_files() {
    let home = std::env::home_dir().unwrap();
    let mut place = Location::default();
    assert_eq!(place.folder("~"), home);
    assert_eq!(place.folder(" ~/my src\n"), home.join("my src"));
    #[cfg(windows)]
    assert_eq!(place.folder(r"~\src"), home.join("src"));
    assert_eq!(place.folder("\t/work "), Path::new("/work"));
    for text in ["", " ", "src", "./src", "~backup"] {
        assert!(!place.folder(text).is_absolute(), "{text}");
    }
    // The next search starts with what this one has understood.
    let typed = place.typed(" /work \n").to_str().unwrap().to_owned();
    assert_eq!(typed, "/work");
    place.assigned = Some(typed.clone());
    assert_eq!(place.folder(&typed), Path::new("/work"));
    place.assigned = Some("/work ".into());
    assert_eq!(place.typed("/work "), Path::new("/work "));
    assert_eq!(place.folder("/work "), Path::new("/work "));
}
