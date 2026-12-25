//! The address row of Files and Git names the computer, the project and the
//! branch. Its list changes the project of the window: Files leads, and Git
//! joins it unless the user gave that pane a folder of its own.
mod origin;

use super::{
    Follow, Kind, Load, Page, UiColors, Views,
    browser::{Action, Menu},
    data, display_path,
    dropdown::Place,
    filename, files_views, git_views, msg, strip, tip, tr,
};
use crate::{
    context_menu::{Actions, matches_shortcut},
    i18n::shortcut,
};
use gpui::{
    Bounds, Context, Div, EventEmitter, KeyDownEvent, MouseButton, PathPromptOptions, Pixels, Task,
    Window, div, point, prelude::*, px, rgb,
};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

const SHORTCUT: &str = "Alt+P";
const RECENT: usize = 8;
/// What the branch and the marks beside the address leave to it.
const ADDRESS: Pixels = px(88.);

/// A choice for the whole window. Tabs applies it to Files and Git together.
#[derive(Clone)]
pub(crate) enum Choice {
    /// Only this pane returns to the project.
    Rejoin,
    /// The project is where the active terminal is.
    Active,
    Folder(PathBuf),
}
impl EventEmitter<Choice> for Views {}

/// What the window knows about the pane.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Link {
    /// The pane shows a folder of its own.
    pub own: bool,
    /// The project follows the active terminal.
    pub active: bool,
}

#[derive(Default)]
pub(super) struct Line {
    pub link: Link,
    /// The button that opens the list.
    button: Rc<Cell<Bounds<Pixels>>>,
    width: Rc<Cell<Pixels>>,
    /// The width of the line and the source button of Git together. A label in
    /// that button takes its space from the line, but not from this.
    pub room: Rc<Cell<Pixels>>,
    /// The branch that Git last reported to this pane, and its repository.
    head: Option<(PathBuf, String)>,
    _task: Option<Task<()>>,
}

/// Projects of all windows, the last one first.
#[derive(Default)]
struct Recent(Vec<PathBuf>);
impl gpui::Global for Recent {}

pub(crate) fn recent(cx: &gpui::App) -> Vec<PathBuf> {
    cx.try_global::<Recent>()
        .map_or_else(Vec::new, |recent| recent.0.clone())
}

/// Add the projects of a saved window behind the ones of this run.
pub(crate) fn restore_recent(paths: Vec<PathBuf>, cx: &mut gpui::App) {
    let recent = &mut cx.default_global::<Recent>().0;
    for path in paths {
        if recent.len() < RECENT && path.is_absolute() && !recent.contains(&path) {
            recent.push(path);
        }
    }
}

fn remember(recent: &mut Vec<PathBuf>, path: &Path) {
    recent.retain(|other| other != path);
    recent.insert(0, path.to_owned());
    recent.truncate(RECENT);
}

/// A path that starts at the home folder of the user, if it is below that.
pub(crate) fn short_path(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => display_path(&Path::new("~").join(rest)),
        None => display_path(path),
    }
}

fn label(path: &Path, home: Option<&Path>) -> String {
    format!("{}  ·  {}", filename(path), short_path(path, home))
}

/// The label of a project in the list. The path comes last, as it can be cut.
fn row(path: &Path, home: Option<&Path>, cx: &gpui::App) -> String {
    match origin::text(path, cx) {
        Some(origin) => format!(
            "{}  ·  {origin}  ·  {}",
            filename(path),
            short_path(path, home)
        ),
        None => label(path, home),
    }
}

impl Views {
    pub(crate) fn set_link(&mut self, link: Link, cx: &mut Context<Self>) {
        if self.line.link != link {
            self.line.link = link;
            cx.notify();
        }
    }

    pub(super) fn remember_project(path: &Path, cx: &mut Context<Self>) {
        let recent = &mut cx.default_global::<Recent>().0;
        if recent.first().is_none_or(|first| first != path) {
            remember(recent, path);
        }
    }

    /// The repository that contains the folder, or the folder itself.
    fn project(&self) -> &Path {
        let repo = &self.file_status.snapshot.repo;
        if self.kind == Kind::Files && !repo.as_os_str().is_empty() && self.root.starts_with(repo) {
            repo
        } else {
            &self.root
        }
    }

    pub(super) fn set_head(&mut self, branch: String, cx: &mut Context<Self>) {
        self.line.head = Some((self.root.clone(), branch));
        Self::learn_origin(&self.root, cx);
    }

    /// The tooltip names what this repository belongs to.
    pub(super) fn learn_origin(repo: &Path, cx: &mut Context<Self>) {
        origin::learn([repo.to_owned()], cx);
    }

    fn origins_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu
            && matches!(menu.place, Place::Line(_))
        {
            let home = std::env::home_dir();
            menu.actions.rename(|action| match action {
                Action::Project(Choice::Folder(path)) => Some(row(path, home.as_deref(), cx)),
                _ => None,
            });
        }
        cx.notify();
    }

    /// The history names the branch at the commit that is checked out.
    pub(super) fn head_from_history(&mut self, cx: &mut Context<Self>) {
        let head = match &self.page {
            Some(Load::Ready(Page::Preview(page))) => page.doc.history.as_ref().and_then(|h| {
                h.graph
                    .iter()
                    .find_map(|node| data::git::checked_out(&node.refs))
            }),
            _ => None,
        };
        if let Some(branch) = head {
            let branch = branch.to_owned();
            self.set_head(branch, cx);
        }
    }

    /// Reuse what a pane already knows. Source Control names the branch of the
    /// list that it shows. Otherwise Files is newer, as it watches the repository.
    fn branch(&self, cx: &Context<Self>) -> Option<String> {
        let project = self.project();
        let watched = |views: &Self| {
            let snapshot = &views.file_status.snapshot;
            (snapshot.repo == project && !snapshot.branch.is_empty())
                .then(|| snapshot.branch.clone())
        };
        let known = |views: &Self| {
            let (root, branch) = views.line.head.as_ref()?;
            (root == project && *root == views.root).then(|| branch.clone())
        };
        let listed = self
            .git_panel
            .listed()
            .filter(|repo| repo.root == project)
            .map(|repo| repo.branch.clone());
        let me = cx.entity_id();
        // This view is being updated and cannot be read through its entity.
        let others = |views: Vec<gpui::Entity<Self>>, find: &dyn Fn(&Self) -> Option<String>| {
            views
                .iter()
                .filter(|other| other.entity_id() != me)
                .find_map(|other| find(other.read(cx)))
        };
        listed
            .or_else(|| watched(self))
            .or_else(|| others(files_views(cx), &watched))
            .or_else(|| known(self))
            .or_else(|| others(git_views(cx), &known))
    }

    /// Git panes repeat the branch that Files watches.
    pub(super) fn branch_changed(repo: &Path, cx: &mut Context<Self>) {
        for git in git_views(cx) {
            if git.read(cx).root == repo {
                git.update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// What the line stands for, in words.
    fn project_text(&self, cx: &Context<Self>) -> (String, &'static str) {
        let names: Vec<_> = self
            .place()
            .map(str::to_owned)
            .into_iter()
            .chain([filename(self.project())])
            .chain(self.branch(cx))
            .collect();
        let hint = self
            .own_hint()
            .unwrap_or(tr("Choose the project for Files and Git"));
        let mut names = names.join(" / ");
        if let Some(origin) = origin::text(self.project(), cx) {
            names = format!("{names}  ·  {origin}");
        }
        (names, hint)
    }

    fn project_tip(&self, cx: &Context<Self>) -> String {
        let (names, hint) = self.project_text(cx);
        let path = display_path(&self.root);
        format!("{names}\n{path}\n{hint}    {}", shortcut(SHORTCUT))
    }

    /// The name of a remote host stays whole. A narrow Files pane gives it a
    /// row of its own.
    pub(super) fn host_row(&self, ui: UiColors, cx: &Context<Self>) -> Option<Div> {
        self.host_apart()
            .then(|| strip(ui, cx).pt_1().child(self.project_button(ui, cx)))
    }

    fn host_apart(&self) -> bool {
        self.kind == Kind::Files && self.remote() && self.bar_width() < px(420.)
    }

    /// The computer. It opens the list of projects.
    fn project_button(&self, ui: UiColors, cx: &Context<Self>) -> Div {
        let bounds = self.line.button.clone();
        let width = self.line.width.get();
        let remote = self.remote();
        let (names, hint) = self.project_text(cx);
        let open = matches!(&self.menu, Some(menu) if matches!(menu.place, Place::Line(_)));
        let icon = match self.place() {
            Some(_) if remote => crate::icon!("server", 15.),
            Some(_) => crate::icon!("monitor", 15.),
            None => crate::icon!("folder", 15.),
        };
        let button = crate::button::button("project-line", format!("{names}. {hint}"))
            .aria_expanded(open)
            .aria_keyshortcuts(crate::platform::shortcuts::words(shortcut(SHORTCUT)))
            .flex()
            .items_center()
            .justify_center()
            .gap_1()
            .h(px(24.))
            .min_w(px(24.))
            .px_1()
            .rounded_md()
            .text_color(rgb(ui.link))
            .hover(move |s| s.bg(rgb(ui.hover)))
            .when(open, |s| s.bg(rgb(ui.hover)))
            .when(self.menu.is_none(), |s| {
                s.tooltip(tip(self.project_tip(cx)))
            })
            .child(icon)
            // The icon stands for this computer where space is short.
            .when(remote || width >= px(560.), |s| {
                s.children(self.place().map(str::to_owned))
            })
            .when(remote || width >= px(200.), |s| {
                s.child(super::chevron(true, ui.muted))
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::click_projects))
            .map(Self::by_key(cx, |v, _, w, cx| v.open_projects(w, cx)));
        div()
            .flex_none()
            .child(button)
            .on_children_prepainted(move |children, _, _| {
                if let Some(button) = children.first() {
                    bounds.set(*button);
                }
            })
    }

    fn click_projects(&mut self, _: &gpui::MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.prevent_default();
        cx.stop_propagation();
        self.open_projects(w, cx);
    }

    /// The computer, the address and the branch in the row of the address.
    /// The end of the address, which stays visible, names the project.
    pub(super) fn project_line(
        &self,
        address: impl IntoElement,
        ui: UiColors,
        cx: &Context<Self>,
    ) -> Div {
        let width = self.line.width.clone();
        let remote = self.remote();
        let row = div()
            .flex()
            // Git gives a long name of a host a line of its own.
            .when(remote, |s| s.flex_wrap())
            .w_full()
            .items_center()
            .gap_1()
            .when(!self.host_apart(), |s| s.child(self.project_button(ui, cx)))
            .child(div().flex().flex_1().min_w(ADDRESS).child(address))
            .children(self.branch(cx).map(|branch| {
                div()
                    .id("project-branch")
                    // The tooltip has the whole name.
                    .min_w_0()
                    .max_w(gpui::relative(0.35))
                    .truncate()
                    .cursor_pointer()
                    .text_color(rgb(ui.muted))
                    .when(self.menu.is_none(), |s| {
                        s.tooltip(tip(self.project_tip(cx)))
                    })
                    .child(branch)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::click_projects))
            }));
        div()
            .flex_1()
            .min_w(ADDRESS + px(28.))
            .child(row)
            .on_children_prepainted(move |children, w, _| {
                if let Some(row) = children.first()
                    && width.replace(row.size.width) != row.size.width
                {
                    w.request_animation_frame();
                }
            })
    }

    /// Why this pane does not show the project of the window.
    pub(super) fn own_hint(&self) -> Option<&'static str> {
        self.line.link.own.then(|| match self.kind {
            Kind::Files => tr("Another Files pane leads. Click to use this folder for Git."),
            _ => tr("This pane keeps its own folder. Open the list to rejoin the project."),
        })
    }

    /// Whether the key opened the list.
    pub(super) fn project_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let used = self.kind != Kind::Editor
            && !self.address_composing(cx)
            && !crate::platform::input::types_character(e, cx)
            && matches_shortcut(e, SHORTCUT);
        if used && !e.is_held {
            self.open_projects(w, cx);
        }
        used
    }

    /// Open the list for a command. It has no place before the pane is drawn.
    pub(crate) fn show_projects(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let open = matches!(&self.menu, Some(menu) if matches!(menu.place, Place::Line(_)));
        if !open && !self.address_composing(cx) {
            self.open_projects(w, cx);
        }
    }

    fn open_projects(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // The arrow keys must reach the list, not a terminal or a message.
        let before = crate::button::keyboard(w, cx);
        if let Some(focus) = &self.pane_focus {
            w.focus(focus, cx);
        }
        let line = self.line.button.get();
        let mut actions = Actions::wide(point(line.left(), line.bottom()));
        let git = self.kind == Kind::Git;
        let own = git && self.line.link.own;
        if own {
            actions.push(
                tr("Rejoin the project"),
                "",
                Some(Action::Project(Choice::Rejoin)),
            );
        }
        let follow = actions.push(
            Self::mode_label(&Follow::Active),
            "",
            Some(Action::Project(Choice::Active)),
        );
        follow.checked = !own && self.line.link.active;
        follow.divider = own;
        actions.push(tr("Choose folder…"), "", Some(Action::PickProject));
        let home = std::env::home_dir();
        let current = self.project().to_owned();
        let group = move |actions: &mut Actions<Action>,
                          title: &'static str,
                          paths: Vec<PathBuf>,
                          cx: &mut Context<Self>| {
            if paths.is_empty() {
                return;
            }
            origin::learn(paths.iter().cloned(), cx);
            actions.push(tr(title), "", None).divider = true;
            for path in paths {
                let checked = path == current;
                let name = row(&path, home.as_deref(), cx);
                actions
                    .push(name, "", Some(Action::Project(Choice::Folder(path))))
                    .checked = checked;
            }
        };
        group(&mut actions, "Recent projects", recent(cx), cx);
        // Read the folders once, when the list opens.
        let loading = self.local_service.clone().map(|socket| {
            let folders = cx.background_spawn(async move {
                let list = crate::wire::SessionList::brief(&socket).await.ok()?;
                let mut folders = Vec::new();
                for entry in list.entries.into_iter().filter(|e| e.exit.is_none()) {
                    let now = crate::platform::process::working_directory(entry.pid).ok();
                    let folder = now.or_else(|| entry.directory.map(PathBuf::from));
                    folders.extend(folder.filter(|path| !folders.contains(path)));
                }
                Some(folders)
            });
            cx.spawn(async move |this, cx| {
                let folders = folders.await;
                let _ = this.update(cx, |v, cx| {
                    let Some(menu) = v
                        .menu
                        .as_mut()
                        .filter(|menu| matches!(menu.place, Place::Line(_)))
                    else {
                        return;
                    };
                    match folders {
                        Some(folders) => group(&mut menu.actions, "Open terminals", folders, cx),
                        None => {
                            let error = tr("Connection lost. Check the session list.");
                            menu.actions.push(error, "", None);
                        }
                    }
                    cx.notify();
                });
            })
        });
        self.menu = Some(Menu {
            place: Place::Line(before),
            ..Menu::at_pointer(actions, loading)
        });
        cx.notify();
    }

    pub(super) fn pick_project(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: Some(tr("Choose folder…").into()),
        });
        self.line._task = Some(cx.spawn(async move |this, cx| {
            let result = picker.await.map_err(anyhow::Error::from).and_then(|r| r);
            let _ = this.update(cx, |v, cx| match result {
                Ok(paths) => {
                    if let Some(path) = paths.into_iter().flatten().next() {
                        v.choose_project(Choice::Folder(path), cx);
                    }
                }
                Err(error) => {
                    v.notice = Some(format!("{} {error}", tr("Enter a folder path.")));
                    cx.notify();
                }
            });
        }));
    }

    /// Nothing changes unless the folder can be read.
    pub(super) fn choose_project(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let Choice::Folder(path) = choice else {
            cx.emit(choice);
            return;
        };
        let folder = path.clone();
        let read = cx.background_spawn(async move { std::fs::read_dir(&folder).map(drop) });
        self.line._task = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |v, cx| match result {
                Ok(()) => {
                    Self::remember_project(&path, cx);
                    cx.emit(Choice::Folder(path));
                }
                Err(error) => {
                    cx.default_global::<Recent>().0.retain(|p| *p != path);
                    let error = msg("Cannot list {}. {}", &[&display_path(&path), &error]);
                    v.notice = Some(error);
                    cx.notify();
                }
            });
        }));
    }
}

#[test]
fn recent_projects_stay_few_and_start_with_the_last_one() {
    let mut recent = Vec::new();
    for i in 0..12 {
        remember(&mut recent, Path::new(&format!("/work/{i}")));
    }
    remember(&mut recent, Path::new("/work/9"));
    assert_eq!(recent.len(), RECENT);
    assert_eq!(recent[0], Path::new("/work/9"));
    assert_eq!(recent[1], Path::new("/work/11"));
}

#[cfg(unix)]
#[test]
fn a_project_is_listed_by_name_and_folder() {
    let home = Some(Path::new("/home/me"));
    assert_eq!(
        label(Path::new("/home/me/a/shop"), home),
        "shop  ·  ~/a/shop"
    );
    assert_eq!(label(Path::new("/srv/shop"), home), "shop  ·  /srv/shop");
    assert_eq!(short_path(Path::new("/home/me"), home), "~");
}
