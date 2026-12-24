//! `gladterm git`
use super::{Answer, Order, file::local};
use crate::{
    tabs::{Tabs, docks::Item},
    views::{
        Follow, Kind, Views,
        control::{self, GitTarget, failed, settle},
        instances,
    },
};
use anyhow::{Result, ensure};
use gladterm_control::commands::{
    Failure, FilePath,
    git::{GitFollow, GitView, GitViews, InWindow},
};
use gpui::{AsyncWindowContext, Context, Entity, WeakEntity, Window, prelude::*};
use std::path::PathBuf;

/// What to show before its versions are looked up.
enum Wanted {
    Known(GitTarget),
    Versions(Option<String>, String),
    Patch { staged: bool },
}

/// The options that choose a file, a repository and a view.
struct Scope {
    file: Option<FilePath>,
    folder: Option<FilePath>,
    view: Option<u64>,
}

impl Tabs {
    fn git_info(&self, item: &Item, cx: &Context<Self>) -> Result<GitView> {
        let pane = self.docks.panes.get(item);
        let pane = pane.ok_or_else(|| Failure::missing("The Git view was closed."))?;
        Ok(pane.view.read(cx).git_info(&self.view_place(item)))
    }

    fn show_in_git(
        &mut self,
        wanted: Wanted,
        scope: Scope,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let (item, pane) = self.reveal_view(Kind::Git, scope.view, order, w, cx)?;
        let (file, folder) = (scope.file.map(local), scope.folder.map(local));
        let task = cx.spawn_in(w, async move |tabs, cx| {
            // A new view finds its folder first.
            settle(&pane, |v, _| v.git_ready(), cx).await?;
            let current = matches!(wanted, Wanted::Known(GitTarget::Current));
            if current && file.is_none() && folder.is_none() {
                return git_result(&tabs, &item, &pane, false, cx).await;
            }
            let start = pane.read_with(cx, |v, _| v.root().to_owned());
            let named = folder.is_some();
            let (root, file, wanted) = cx
                .background_spawn(async move {
                    let (root, file) =
                        control::repository(&start, folder.as_deref(), file.as_deref())?;
                    let wanted = match wanted {
                        Wanted::Versions(from, to) => {
                            Wanted::Known(GitTarget::resolve(&root, from.as_deref(), &to)?)
                        }
                        wanted => wanted,
                    };
                    Ok::<_, Failure>((root, file, wanted))
                })
                .await?;
            go_to_repository(&pane, &root, named, cx).await?;
            let (target, patch) = match wanted {
                // A file alone means its history.
                Wanted::Known(GitTarget::Current) if file.is_some() => (GitTarget::History, None),
                Wanted::Known(target) => (target, None),
                Wanted::Patch { staged } => (GitTarget::Status, Some(staged)),
                Wanted::Versions(..) => unreachable!("looked up above"),
            };
            show(&pane, &root, target, file.clone(), cx)?;
            if let Some(staged) = patch {
                settle(&pane, |v, _| v.git_ready(), cx).await?;
                show(&pane, &root, GitTarget::Patch { staged }, file, cx)?;
            }
            git_result(&tabs, &item, &pane, true, cx).await
        });
        Answer::later(task, cx)
    }

    fn change_git(
        &mut self,
        view: Option<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Views, &mut Window, &mut Context<Views>) -> Result<()>,
    ) -> Result<Answer> {
        let (item, pane) = self.open_view(Kind::Git, view)?;
        pane.update(cx, |v, cx| change(v, w, cx))?;
        let task = cx.spawn_in(w, async move |tabs, cx| {
            git_result(&tabs, &item, &pane, false, cx).await
        });
        Answer::later(task, cx)
    }

    pub(super) fn git_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::Show {
                commit,
                file,
                directory: folder,
                view,
            } => {
                let wanted = match commit {
                    Some(commit) => Wanted::Versions(None, commit),
                    None => Wanted::Known(GitTarget::Current),
                };
                self.show_in_git(wanted, Scope { file, folder, view }, order, w, cx)
            }
            InWindow::Diff {
                file,
                staged,
                unstaged,
                from,
                to,
                directory: folder,
                view,
            } => {
                let wanted = match (from, to) {
                    (None, Some(_)) => {
                        return Err(Failure::usage("--to needs --from.").into());
                    }
                    (Some(_), _) if staged || unstaged => {
                        return Err(Failure::usage(
                            "Use --from, --staged or --unstaged, not several of them.",
                        )
                        .into());
                    }
                    (Some(from), to) => {
                        Wanted::Versions(Some(from), to.unwrap_or_else(|| "HEAD".into()))
                    }
                    (None, None) if staged || unstaged => {
                        ensure!(
                            staged != unstaged && file.is_some(),
                            Failure::usage("Use --staged or --unstaged with one PATH.")
                        );
                        Wanted::Patch { staged }
                    }
                    (None, None) => Wanted::Known(GitTarget::Worktree),
                };
                self.show_in_git(wanted, Scope { file, folder, view }, order, w, cx)
            }
            InWindow::History {
                file,
                directory: folder,
                view,
            } => {
                let wanted = Wanted::Known(GitTarget::History);
                self.show_in_git(wanted, Scope { file, folder, view }, order, w, cx)
            }
            InWindow::Status {
                directory: folder,
                view,
            } => {
                let wanted = Wanted::Known(GitTarget::Status);
                self.show_in_git(
                    wanted,
                    Scope {
                        file: None,
                        folder,
                        view,
                    },
                    order,
                    w,
                    cx,
                )
            }
            InWindow::Blame { file, view } => {
                let wanted = Wanted::Known(GitTarget::Blame);
                self.show_in_git(
                    wanted,
                    Scope {
                        file: Some(file),
                        folder: None,
                        view,
                    },
                    order,
                    w,
                    cx,
                )
            }
            InWindow::Views {} => {
                let mut items = self.views_of(Kind::Git);
                items.sort_by_key(Item::id);
                let views = items.iter().map(|item| self.git_info(item, cx));
                Answer::now(GitViews {
                    window: order.window,
                    views: views.collect::<Result<_>>()?,
                })
            }
            InWindow::Folder { path, view } => {
                let (item, pane) = self.open_view(Kind::Git, view)?;
                let path = local(path);
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let root = cx
                        .background_spawn(async move {
                            control::repository(&path, Some(&path), None).map(|(root, _)| root)
                        })
                        .await?;
                    settle(&pane, |v, _| v.git_ready(), cx).await?;
                    go_to_repository(&pane, &root, true, cx).await?;
                    git_result(&tabs, &item, &pane, false, cx).await
                });
                Answer::later(task, cx)
            }
            InWindow::Follow {
                follow,
                session,
                files,
                view,
            } => {
                ensure!(
                    session.is_none() || follow == GitFollow::Session,
                    Failure::usage("--session needs WHAT session.")
                );
                ensure!(
                    files.is_none() || follow == GitFollow::Files,
                    Failure::usage("--files needs WHAT files.")
                );
                let follow = match follow {
                    GitFollow::Auto => Follow::Auto,
                    GitFollow::Fixed => Follow::Fixed,
                    GitFollow::Active => Follow::Active,
                    GitFollow::Session => self.follow_session(session, cx)?,
                    GitFollow::Files => {
                        let id = match files {
                            // It can be in another window, as in the menu.
                            Some(id) if instances::files(id, cx).is_some() => id,
                            files => self.open_view(Kind::Files, files)?.0.id(),
                        };
                        Follow::Files(id)
                    }
                };
                self.change_git(view, w, cx, |v, w, cx| {
                    v.check_writing(w, cx)?;
                    v.follow_source(follow, cx);
                    Ok(())
                })
            }
            InWindow::Set {
                split,
                list_files,
                view,
            } => {
                let (split, list) = (split.map(|v| v.on()), list_files.map(|v| v.on()));
                self.change_git(view, w, cx, |v, _, cx| v.set_diff(split, list, cx))
            }
            InWindow::Refresh { view } => self.change_git(view, w, cx, |v, _, cx| {
                ensure!(
                    v.git_ready(),
                    failed("Git is still working in this view. Try again later.")
                );
                v.refresh_view(cx);
                Ok(())
            }),
        }
    }
}

fn show(
    pane: &Entity<Views>,
    root: &std::path::Path,
    target: GitTarget,
    file: Option<PathBuf>,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    pane.update(cx, |v, cx| {
        ensure!(
            v.root() == root,
            failed("The view went to another repository. Try again.")
        );
        v.show_git(target, file, cx)
    })
}

/// The view stays in this repository afterwards, as after typing its folder.
/// Without a named folder, a view that is there already keeps following.
async fn go_to_repository(
    pane: &Entity<Views>,
    root: &std::path::Path,
    named: bool,
    cx: &mut AsyncWindowContext,
) -> Result<()> {
    if pane.read_with(cx, |v, _| v.root() == root) {
        if named {
            pane.update(cx, |v, cx| v.pin_directory(cx));
        }
        return Ok(());
    }
    let target = root.to_owned();
    pane.update_in(cx, |v, w, cx| {
        v.check_writing(w, cx)?;
        // Else news from the terminal that a new view follows ends this visit.
        v.pin_directory(cx);
        v.navigate(target, cx);
        anyhow::Ok(())
    })??;
    settle(pane, |v, _| v.git_ready(), cx).await?;
    pane.read_with(cx, |v, _| {
        ensure!(
            v.root() == root,
            failed(v.notice.clone().unwrap_or_else(|| {
                "The view did not go to this repository. Try again.".into()
            }))
        );
        Ok(())
    })
}

async fn git_result(
    tabs: &WeakEntity<Tabs>,
    item: &Item,
    pane: &Entity<Views>,
    strict: bool,
    cx: &mut AsyncWindowContext,
) -> Result<GitView> {
    settle(pane, |v, _| v.git_ready(), cx).await?;
    if strict {
        pane.read_with(cx, |v, _| v.check_git())?;
    }
    tabs.update(cx, |tabs, cx| tabs.git_info(item, cx))?
}
