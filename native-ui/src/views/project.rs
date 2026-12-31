//! The folder row of Files and Git. Its menu changes the project of the window:
//! Files leads, and Git joins it unless the user gave that pane a folder of its
//! own.
pub(crate) mod menu;

use super::{
    Follow, Kind, Load, Page, UiColors, Views, browser::tool_if, data, display_path, files_views,
    git_views, msg, strip, tip, tr,
};
use crate::{context_menu::Actions, i18n::shortcut, platform::files};
use gpui::{
    App, Context, Div, EventEmitter, FocusHandle, KeyDownEvent, Stateful, Task, Window, div,
    prelude::*, px, rgb,
};
use menu::FolderMenu;
use std::path::{Path, PathBuf};

/// More than the menu shows, because it leaves out the open terminals.
const KEPT: usize = 32;
const SHOWN: usize = 10;

/// A row of the menu. Tabs applies the choice to Files and Git together.
#[derive(Clone)]
pub(crate) enum Choice {
    /// Every project, in Search.
    All,
    /// The conversation in Chat, in Search.
    Conversation,
    /// A fixed folder is the one that the pane shows now. With Auto a Git pane
    /// returns to the project.
    Follow(Follow),
    Pick,
    Folder(PathBuf),
}
impl EventEmitter<Choice> for Views {}

/// What the window knows about the pane.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Link {
    /// The pane shows a folder of its own.
    pub own: bool,
    /// What a pane follows that shows the project of the window.
    pub project: Follow,
}

#[derive(Default)]
pub(super) struct Line {
    link: Link,
    row: menu::Row,
    menu: Option<FolderMenu>,
    /// The branch that Git last reported to this pane, and its repository.
    head: Option<(PathBuf, String)>,
    /// A newer choice or address drops the one that is still read.
    pub(super) _task: Option<Task<()>>,
}

/// Folders that the user opened in any window and projects that a pane showed,
/// the last one first.
#[derive(Default)]
struct Recent(Vec<PathBuf>);
impl gpui::Global for Recent {}

pub(crate) fn recent(cx: &App) -> Vec<PathBuf> {
    cx.try_global::<Recent>()
        .map_or_else(Vec::new, |recent| recent.0.clone())
}

/// Add the folders of a saved window behind the ones of this run.
pub(crate) fn restore_recent(paths: Vec<PathBuf>, cx: &mut App) {
    let recent = &mut cx.default_global::<Recent>().0;
    for path in paths {
        if recent.len() < KEPT && path.is_absolute() && !recent.contains(&path) {
            recent.push(path);
        }
    }
}

pub(super) fn put_first(recent: &mut Vec<PathBuf>, path: &Path, kept: usize) {
    recent.retain(|other| other != path);
    recent.insert(0, path.to_owned());
    recent.truncate(kept);
}

/// Call this only for a folder that was read. Closing the window saves the list.
pub(super) fn remember(path: &Path, cx: &mut App) {
    let recent = &mut cx.default_global::<Recent>().0;
    if recent.first().is_none_or(|first| first != path) {
        put_first(recent, path, KEPT);
    }
}

/// Remember a folder unless it cannot be read.
pub(crate) fn remember_readable(path: PathBuf, cx: &mut App) {
    if recent(cx).first() == Some(&path) {
        return;
    }
    let read = cx.background_spawn(async move { readable(&path) });
    cx.spawn(async move |cx| {
        if let Ok(path) = read.await {
            cx.update(|cx| remember(&path, cx));
        }
    })
    .detach();
}

/// The real path of a folder that can be listed.
fn readable(path: &Path) -> std::io::Result<PathBuf> {
    let path = files::canonicalize(path)?;
    std::fs::read_dir(&path)?;
    Ok(path)
}

/// A path that starts at the home folder of the user, if it is below that.
pub(crate) fn short_path(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => display_path(&Path::new("~").join(rest)),
        None => display_path(path),
    }
}

/// The branch at this folder, if a visible Files pane shows the folder or
/// watches the repository there.
pub(crate) fn branch_of(folder: &str, cx: &App) -> Option<String> {
    let folder = Path::new(folder);
    files_views(cx).into_iter().find_map(|views| {
        let views = views.read(cx);
        let snapshot = &views.file_status.snapshot;
        let here = views.root == folder || snapshot.repo == folder;
        (here && !snapshot.branch.is_empty()).then(|| snapshot.branch.clone())
    })
}

impl Views {
    pub(crate) fn set_link(&mut self, link: Link, cx: &mut Context<Self>) {
        if self.line.link != link {
            self.line.link = link;
            cx.notify();
        }
    }

    pub(super) fn set_head(&mut self, branch: String) {
        self.line.head = Some((self.root.clone(), branch));
    }

    /// The history names the branch at the commit that is checked out.
    pub(super) fn head_from_history(&mut self) {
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
            self.set_head(branch);
        }
    }

    /// Reuse what a pane already knows. Source Control names the branch of the
    /// list that it shows. Otherwise Files is newer, as it watches the repository.
    fn branch(&self, cx: &Context<Self>) -> Option<String> {
        let listed = self.git_panel.listed();
        let listed = listed.filter(|repo| repo.root == self.root);
        let watched = |views: gpui::Entity<Self>| {
            let snapshot = &views.read(cx).file_status.snapshot;
            (snapshot.repo == self.root && !snapshot.branch.is_empty())
                .then(|| snapshot.branch.clone())
        };
        let known = |views: &Self| {
            let (root, branch) = views.line.head.as_ref()?;
            (*root == self.root && views.root == self.root).then(|| branch.clone())
        };
        // This view is being updated and cannot be read through its entity.
        let others = || {
            let mut views = git_views(cx).into_iter();
            views.find_map(|v| (v.entity_id() != cx.entity_id()).then(|| known(v.read(cx)))?)
        };
        listed
            .map(|repo| repo.branch.clone())
            .or_else(|| files_views(cx).into_iter().find_map(watched))
            .or_else(|| known(self))
            .or_else(others)
    }

    /// Git panes repeat the branch that Files watches.
    pub(super) fn branch_changed(repo: &Path, cx: &mut Context<Self>) {
        for git in git_views(cx) {
            if git.read(cx).root == repo {
                git.update(cx, |_, cx| cx.notify());
            }
        }
    }

    /// What the pane really follows, itself or through the project.
    fn following(&self) -> &Follow {
        match &self.follow {
            Follow::Auto => &self.line.link.project,
            follow => follow,
        }
    }

    fn folder_button(&self, ui: UiColors, cx: &Context<Self>) -> Stateful<Div> {
        let follow = self.following();
        let (icon, number) = menu::source(follow, cx);
        let own = self.line.link.own;
        let hint = match self.kind {
            _ if !own => tr("Choose the project for Files and Git"),
            Kind::Files => tr("Another Files pane leads. Click to use this folder for Git."),
            _ => tr("This pane keeps its own folder. Open the list to rejoin the project."),
        };
        let label = format!(
            "{}\n{hint}    {}",
            Self::mode_label(follow),
            shortcut("Ctrl+L")
        );
        let open = self.line.menu.is_some();
        menu::source_button(
            Some(icon),
            number,
            &label,
            open,
            cx,
            |v: &mut Self, w, cx| {
                if v.line.menu.is_some() {
                    v.close_folders(cx);
                } else {
                    v.open_folders(w, cx);
                }
            },
        )
        .flex_none()
        .when(own, |s| s.text_color(rgb(ui.warning)))
    }

    /// The button of the folder, the path and Refresh, below the other buttons
    /// of Files and Git. The name of a remote host stays whole. A narrow pane
    /// gives it a row of its own.
    pub(super) fn path_row(&self, path: impl IntoElement, ui: UiColors, cx: &Context<Self>) -> Div {
        let host = self.host();
        let host = host.map(|host| div().flex_none().child(host.to_owned()));
        let (above, beside) = if self.bar_width() < px(432.) {
            (host, None)
        } else {
            (None, host)
        };
        let open = self.line.menu.is_some();
        let button = self.folder_button(ui, cx);
        let row = menu::folder_row(&self.line.row, open, button, Some(path));
        let icon = crate::icon!("rotate-cw", 16.);
        let refresh = tool_if(true, "Refresh", icon, ui, cx, Self::refresh_shown);
        div()
            .flex_none()
            .flex()
            .flex_col()
            .children(above.map(|host| strip(ui, cx).pt_1().child(host)))
            .child(
                strip(ui, cx)
                    .min_h(px(50.))
                    .border_b_1()
                    .children(beside)
                    .child(row)
                    .child(refresh)
                    .children((self.kind == Kind::Files).then(|| self.root_button(ui, cx))),
            )
    }

    fn refresh_shown(&mut self, cx: &mut Context<Self>) {
        if self.kind == Kind::Files {
            self.notice = None;
            self.refresh(cx);
        } else {
            self.refresh_git(cx);
        }
    }

    /// The branch at the end of the other buttons. It takes only the room that
    /// they leave.
    pub(super) fn branch_label(&self, ui: UiColors, cx: &Context<Self>) -> Option<Div> {
        let branch = self.branch(cx)?;
        let label = div()
            .id("git-branch")
            .min_w_0()
            .truncate()
            .text_color(rgb(ui.muted))
            .tooltip(tip(branch.clone()))
            .child(branch);
        Some(
            div()
                .flex()
                .flex_1()
                .min_w(px(40.))
                .justify_end()
                .child(label),
        )
    }

    /// Open the menu for the button, Ctrl+L and commands. Its field gets the
    /// keyboard, so that the user can also type a path.
    pub(crate) fn open_folders(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.address_composing(cx) {
            let before = crate::button::keyboard(w, cx);
            self.focus_address(w, cx);
            self.show_folders(before, cx);
        }
    }

    pub(super) fn show_folders(&mut self, before: Option<FocusHandle>, cx: &mut Context<Self>) {
        if self.line.menu.is_some() || self.address_composing(cx) {
            return;
        }
        let mut actions = Actions::wide(Default::default());
        if self.kind == Kind::Git && self.line.link.own {
            actions.push(
                tr("Rejoin the project"),
                "",
                Some(Choice::Follow(Follow::Auto)),
            );
        }
        let mut menu = FolderMenu::open(
            actions,
            self.following().clone(),
            self.local_service.clone(),
            (self.kind == Kind::Files).then(|| self.root.clone()),
            |views: &mut Self| views.line.menu.as_mut(),
            cx,
        );
        // Choosing again from the field goes to the pane.
        menu.before = before.filter(|focus| *focus != self.address_focus(cx));
        menu.text = self.address_text(cx).to_owned();
        self.menu = None;
        self.line.menu = Some(menu);
        cx.notify();
    }

    pub(crate) fn close_folders(&mut self, cx: &mut Context<Self>) {
        if self.line.menu.take().is_some() {
            cx.notify();
        }
    }

    /// The user edits the path instead of choosing one.
    pub(super) fn path_typed(&mut self, text: &str, cx: &mut Context<Self>) {
        let menu = self.line.menu.as_ref();
        if menu.is_some_and(|menu| menu.text != text) {
            self.close_folders(cx);
        }
    }

    pub(super) fn folder_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.line.menu.as_ref()?;
        Some(menu.render(&self.line.row, cx, Self::choose_folder))
    }

    /// Whether the open menu used the key.
    pub(super) fn folder_menu_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let open = self.line.menu.is_some();
        if !open || e.prefer_character_input || self.address_composing(cx) {
            return false;
        }
        cx.notify();
        let Some(choice) = FolderMenu::key(&mut self.line.menu, e) else {
            return false;
        };
        if choice.is_some() {
            self.choose_folder(choice, w, cx);
        }
        true
    }

    fn choose_folder(&mut self, choice: Option<Choice>, w: &mut Window, cx: &mut Context<Self>) {
        let menu = self.line.menu.take();
        cx.notify();
        let Some((menu, choice)) = menu.zip(choice) else {
            return;
        };
        if let Some(focus) = menu.before.as_ref().or(self.pane_focus.as_ref()) {
            w.focus(focus, cx);
        }
        self.notice = None;
        self.drop_typed_address(cx);
        match choice {
            Choice::Pick => self.pick_project(cx),
            Choice::Folder(path) => self.choose_project(path, cx),
            choice => cx.emit(choice),
        }
    }

    fn pick_project(&mut self, cx: &mut Context<Self>) {
        let picker = menu::pick(cx);
        self.line._task = Some(cx.spawn(async move |this, cx| {
            let result = picker.await;
            let _ = this.update(cx, |v, cx| match result {
                Ok(Some(path)) => v.choose_project(path, cx),
                Ok(None) => {}
                Err(error) => {
                    v.notice = Some(format!("{} {error}", tr("Enter a folder path.")));
                    cx.notify();
                }
            });
        }));
    }

    /// Nothing changes unless the folder can be read.
    fn choose_project(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let folder = path.clone();
        let read = cx.background_spawn(async move { readable(&folder) });
        self.line._task = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |v, cx| match result {
                Ok(folder) => {
                    remember(&folder, cx);
                    cx.emit(Choice::Folder(folder));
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
fn recent_folders_stay_few_and_start_with_the_last_one() {
    let mut recent = Vec::new();
    for i in 0..40 {
        put_first(&mut recent, Path::new(&format!("/work/{i}")), KEPT);
    }
    put_first(&mut recent, Path::new("/work/9"), KEPT);
    assert_eq!(recent.len(), KEPT);
    assert_eq!(recent[0], Path::new("/work/9"));
    assert_eq!(recent[1], Path::new("/work/39"));
}

#[test]
fn only_folders_that_exist_are_remembered() {
    let temp = files::tempdir().unwrap();
    let root = files::canonicalize(temp.path()).unwrap();
    std::fs::write(root.join("file"), "").unwrap();
    assert_eq!(readable(&root.join(".")).unwrap(), root);
    assert!(readable(&root.join("file")).is_err());
    assert!(readable(&root.join("missing")).is_err());
}

#[cfg(unix)]
#[test]
fn a_path_starts_at_the_home_folder() {
    let home = Some(Path::new("/home/me"));
    assert_eq!(short_path(Path::new("/home/me/a/shop"), home), "~/a/shop");
    assert_eq!(short_path(Path::new("/srv/shop"), home), "/srv/shop");
    assert_eq!(short_path(Path::new("/home/me"), home), "~");
}
