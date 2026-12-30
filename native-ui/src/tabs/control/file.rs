//! `gladterm file`, and finding the views of `editor` and `git`.
use super::{Answer, Order, checksums};
use crate::{
    platform,
    tabs::{Tabs, docks::Item},
    views::{
        Follow, Kind, Open, OpenFile, Views,
        control::{self, FileChange, Guard, LookChange, Place, Work, failed, settle},
        instances,
    },
};
use anyhow::{Result, ensure};
use gladterm_control::commands::{
    Failure, FilePath, Nothing,
    file::{
        ArchiveFormat, Columns, CompressionLevel, FilesFollow, FilesView, FilesViews, InWindow,
        Opened,
    },
};
use gpui::{AsyncWindowContext, Context, Entity, Task, WeakEntity, Window, prelude::*};
use serde_json::json;
use std::path::{Path, PathBuf};

/// Entries that one call prints at most.
const MOST: usize = 5000;

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Files => "Files",
        Kind::Editor => "Editor",
        Kind::Git => "Git",
    }
}

fn list_command(kind: Kind) -> &'static str {
    match kind {
        Kind::Files => "file views",
        Kind::Editor => "editor list",
        Kind::Git => "git views",
    }
}

pub(super) fn local(path: FilePath) -> PathBuf {
    path.0.into()
}

impl Tabs {
    /// `--view N`, or the most recent view of this kind.
    pub(super) fn find_view(&self, kind: Kind, view: Option<u64>) -> Result<Option<Item>> {
        let mut views = self.views_of(kind).into_iter();
        let Some(id) = view else {
            return Ok(views.next());
        };
        let found = views.find(|item| item.id() == id).ok_or_else(|| {
            Failure::missing(format!(
                "No {} view {id} in this window. See {}.",
                kind_name(kind),
                list_command(kind)
            ))
        })?;
        Ok(Some(found))
    }

    pub(super) fn open_view(&self, kind: Kind, view: Option<u64>) -> Result<(Item, Entity<Views>)> {
        let found = self.find_view(kind, view)?;
        let found = found.and_then(|item| {
            let pane = self.docks.panes.get(&item)?.view.clone();
            Some((item, pane))
        });
        found.ok_or_else(|| {
            let show = match kind {
                Kind::Files => "file show",
                Kind::Editor => "editor show",
                Kind::Git => "git show",
            };
            Failure::missing(format!(
                "No {} view in this window. Use {show} to add one.",
                kind_name(kind)
            ))
            .into()
        })
    }

    /// Find the view or add one. With --focus, show it and give it the keyboard.
    pub(super) fn reveal_view(
        &mut self,
        kind: Kind,
        view: Option<u64>,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(Item, Entity<Views>)> {
        let found = self.find_view(kind, view)?;
        let item = if order.focus {
            self.check_free(cx)?;
            let item = found.unwrap_or_else(|| self.builtin(kind));
            self.open_tool(item.clone(), w, cx);
            item
        } else {
            found.unwrap_or_else(|| self.add_behind(kind, w, cx))
        };
        let pane = self.docks.panes.get(&item);
        let pane = pane.ok_or_else(|| failed("The view did not open."))?;
        Ok((item, pane.view.clone()))
    }

    /// Files for a path that somebody asked for, as in `files_at_path`.
    fn files_for_path(
        &mut self,
        view: Option<u64>,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(Item, Entity<Views>)> {
        let found = self.find_view(Kind::Files, view)?;
        let hidden = !found.is_some_and(|item| self.tool_visible(&item));
        let (item, pane) = self.reveal_view(Kind::Files, view, order, w, cx)?;
        if hidden {
            pane.update(cx, |v, cx| v.pin_directory(cx));
        }
        Ok((item, pane))
    }

    pub(super) fn view_place(&self, item: &Item) -> Place {
        Place {
            view: item.id(),
            tab: self
                .tool_id(item)
                .and_then(|pane| self.tab_with(pane))
                .map(|tab| tab + 1),
            dock: self.docks.edge(item).map(|side| side.name().into()),
            visible: self.tool_visible(item),
        }
    }

    /// The limits of the caller for changes of files.
    pub(super) fn guard(
        &self,
        order: &Order,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<Guard>>> {
        let caller = self.caller(order, cx)?;
        Ok(cx.background_spawn(async move { Guard::new(caller.await?.agent.is_some()) }))
    }

    /// Terminals of this window, for `follow`.
    pub(super) fn follow_session(
        &self,
        session: Option<u64>,
        cx: &Context<Self>,
    ) -> Result<Follow> {
        let session =
            session.ok_or_else(|| Failure::usage("Choose the terminal with --session N."))?;
        self.pane_with(session, cx)
            .and_then(|pane| self.terminal_in(pane))
            .map(|page| Follow::session(&page.read(cx).view))
            .ok_or_else(|| {
                Failure::missing(format!(
                    "No local terminal with session {session} in this window. See pane list."
                ))
                .into()
            })
    }

    fn files_info(&self, item: &Item, cx: &Context<Self>) -> Result<FilesView> {
        let pane = self.docks.panes.get(item);
        let pane = pane.ok_or_else(|| Failure::missing("The Files view was closed."))?;
        Ok(pane.view.read(cx).files_info(&self.view_place(item)))
    }

    /// Change a Files view and answer when its folders are read.
    fn change_files(
        &mut self,
        view: Option<u64>,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Views, &mut Window, &mut Context<Views>) -> Result<()>,
    ) -> Result<Answer> {
        let (item, pane) = self.open_view(Kind::Files, view)?;
        pane.update(cx, |v, cx| change(v, w, cx))?;
        let task = cx.spawn_in(w, async move |tabs, cx| {
            files_result(&tabs, &item, &pane, cx).await
        });
        Answer::later(task, cx)
    }

    /// As `change_files`, after looking up paths in the background. `folders`
    /// refuses files and links.
    fn change_paths(
        &mut self,
        view: Option<u64>,
        paths: Vec<FilePath>,
        folders: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Views, &[PathBuf], &mut Context<Views>) -> Result<()> + 'static,
    ) -> Result<Answer> {
        let (item, pane) = self.open_view(Kind::Files, view)?;
        let root = pane.read(cx).root().to_owned();
        let task = cx.spawn_in(w, async move |tabs, cx| {
            let folder = root.clone();
            let paths = cx
                .background_spawn(async move {
                    let paths = paths.into_iter().map(local);
                    paths
                        .map(|path| {
                            let path = control::in_view(&folder, &path)?;
                            if folders && !path.symlink_metadata()?.is_dir() {
                                let name = path.display();
                                return Err(Failure::usage(format!("{name} is not a folder.")));
                            }
                            Ok(path)
                        })
                        .collect::<Result<Vec<_>, _>>()
                })
                .await?;
            // A folder that opened a moment ago can still be loading.
            settle(&pane, |v, _| v.files_ready(), cx).await?;
            pane.update(cx, |v, cx| {
                ensure!(
                    v.root() == root,
                    failed("The view went to another folder. Try again.")
                );
                change(v, &paths, cx)
            })?;
            files_result(&tabs, &item, &pane, cx).await
        });
        Answer::later(task, cx)
    }

    /// Open a file in an Editor. Without --focus, a document that somebody
    /// edits stays in front.
    fn open_file(
        &mut self,
        file: OpenFile,
        view: Option<u64>,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(Item, Entity<Views>, gpui::FocusHandle)> {
        let view = view.or_else(|| self.editor_with(&file.path, cx).map(|item| item.id()));
        if let Some((_, pane)) = self
            .find_view(Kind::Editor, view)?
            .and_then(|item| Some((item.clone(), self.docks.panes.get(&item)?)))
        {
            ensure!(
                !pane.view.read(cx).editor_composing(cx),
                "Finish IME input first."
            );
        }
        let (item, pane) = self.reveal_view(Kind::Editor, view, order, w, cx)?;
        let behind = !order.focus && self.focused_views(w, cx).as_ref() == Some(&pane);
        let path = file.path.clone();
        let jumps = file.location.is_some();
        let focus = pane.update(cx, |v, cx| v.open_document(file, behind, cx))?;
        if order.focus {
            self.open_tool(item.clone(), w, cx);
        }
        if !behind && !jumps {
            self.file_opened(&path, cx);
        }
        let id = item.id();
        self.changed(
            "file.opened",
            || json!({"view": id, "path": path.to_string_lossy()}),
        );
        Ok((item, pane, focus))
    }

    /// Change files with a view that is free, or with one that nobody sees.
    fn change_on_disk(
        &mut self,
        paths: Vec<FilePath>,
        change: FileChange,
        standard: bool,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let guard = self.guard(order, cx)?;
        let task = cx.spawn_in(w, async move |tabs, cx| {
            let guard = guard.await?;
            let paths: Vec<PathBuf> = paths.into_iter().map(local).collect();
            let planned = cx
                .background_spawn(async move {
                    let planned = control::plan(&paths, change, standard)?;
                    planned.check(&guard)?;
                    Ok::<_, Failure>(planned)
                })
                .await?;
            let done = tabs.update_in(cx, |tabs, w, cx| {
                tabs.idle_files(w, cx).update(cx, |v, cx| {
                    cx.notify();
                    v.start_change(planned, cx)
                })
            })??;
            let report = done.recv().await;
            control::outcome(report.map_err(|_| {
                Failure::new(
                    gladterm_control::commands::Code::Unknown,
                    "The window closed. Check the files.",
                )
            })?)
        });
        Answer::later(task, cx)
    }

    /// Files that can take on a change, or a view that nobody sees.
    fn idle_files(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Entity<Views> {
        let mut views = self.views_of(Kind::Files);
        // A shown view offers Undo after a move.
        views.sort_by_key(|item| !self.tool_visible(item));
        let free = views.iter().find_map(|item| {
            let pane = &self.docks.panes.get(item)?.view;
            (!pane.read(cx).busy()).then(|| pane.clone())
        });
        free.unwrap_or_else(|| self.worker_view(w, cx))
    }

    /// Extract or compress. `plan` checks the sources in the background, and
    /// the work asks before it puts something at a path.
    fn archive(
        &mut self,
        plan: impl FnOnce(&Guard) -> Result<Work, Failure> + Send + 'static,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let guard = self.guard(order, cx)?;
        let task = cx.spawn_in(w, async move |tabs, cx| {
            let guard = guard.await?;
            let (work, guard) = cx
                .background_spawn(async move { plan(&guard).map(|work| (work, guard)) })
                .await?;
            let (tx, rx) = async_channel::bounded(1);
            let flag = tabs.update_in(cx, |tabs, w, cx| {
                tabs.idle_files(w, cx).update(cx, |v, cx| {
                    let allowed = move |path: &Path| guard.check_whole(path);
                    v.start_work(work, allowed, cx, move |_, result, _| {
                        let _ = tx.try_send(result);
                    })
                })
            })?;
            // The end of the caller also stops the work.
            let _cancel = platform::process::CancelOnDrop::from(flag);
            match rx.recv().await {
                Ok(result) => Ok(control::made(result)?),
                Err(_) => Err(Failure::new(
                    gladterm_control::commands::Code::Unknown,
                    "The window closed. Check the files.",
                )
                .into()),
            }
        });
        Answer::later(task, cx)
    }

    pub(super) fn file_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::Open {
                path,
                line,
                column,
                keep,
                view,
            } => {
                ensure!(
                    column.is_none() || line.is_some(),
                    Failure::usage("--column needs --line.")
                );
                ensure!(
                    line != Some(0) && column != Some(0),
                    Failure::usage("Lines and columns start at 1.")
                );
                let place = line.map(|line| (line, column.unwrap_or(1)));
                let order = order.clone();
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let path = local(path);
                    let (path, folder) = cx
                        .background_spawn(async move {
                            let path = control::existing(&path)?;
                            let meta = path.metadata()?;
                            if !meta.is_file() && !meta.is_dir() {
                                let name = path.display();
                                return Err(Failure::usage(format!(
                                    "{name} is not a regular file."
                                )));
                            }
                            Ok((path, meta.is_dir()))
                        })
                        .await?;
                    if folder {
                        ensure!(place.is_none(), Failure::usage("A folder has no lines."));
                        let (item, _) =
                            go_to_folder(&tabs, path.clone(), view, true, &order, cx).await?;
                        return tabs.update(cx, |tabs, _| Opened {
                            view: item.id(),
                            kind: "files".into(),
                            path: path.to_string_lossy().into(),
                            current: true,
                            visible: tabs.tool_visible(&item),
                        });
                    }
                    open_and_wait(&tabs, path, place, keep, view, &order, cx).await
                });
                Answer::later(task, cx)
            }
            InWindow::Show { path, view } => {
                let Some(path) = path else {
                    let (item, pane) = self.reveal_view(Kind::Files, view, order, w, cx)?;
                    let task = cx.spawn_in(w, async move |tabs, cx| {
                        files_result(&tabs, &item, &pane, cx).await
                    });
                    return Answer::later(task, cx);
                };
                let order = order.clone();
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let path = local(path);
                    let path = cx
                        .background_spawn(async move { control::existing(&path) })
                        .await?;
                    let (item, pane) = tabs.update_in(cx, |tabs, w, cx| {
                        if let Some(item) = tabs.find_view(Kind::Files, view)?
                            && let Some(pane) = tabs.docks.panes.get(&item)
                        {
                            pane.view.read(cx).check_writing(w, cx)?;
                        }
                        let (item, pane) = tabs.files_for_path(view, &order, w, cx)?;
                        pane.update(cx, |v, cx| v.show_file(path, cx));
                        anyhow::Ok((item, pane))
                    })??;
                    settle(&pane, |v, _| v.files_ready() && v.revealed(), cx).await?;
                    let info = files_result(&tabs, &item, &pane, cx).await?;
                    if let Some(notice) = info.notice {
                        return Err(failed(notice));
                    }
                    Ok(info)
                });
                Answer::later(task, cx)
            }
            InWindow::Launch { path, containing } => {
                let guard = self.guard(order, cx)?;
                Answer::background(
                    async move {
                        let guard = guard.await?;
                        let mut path = control::listed(&local(path))?;
                        if containing {
                            path.pop();
                        }
                        // Startup scripts and plugins are there.
                        guard.check(&path)?;
                        platform::files::open_default(&path).map_err(|e| {
                            let gio = if cfg!(target_os = "linux") {
                                " and GIO"
                            } else {
                                ""
                            };
                            failed(format!("Check the default app{gio}. {e}"))
                        })?;
                        Ok(Nothing)
                    },
                    cx,
                )
            }
            InWindow::Views {} => {
                let mut items = self.views_of(Kind::Files);
                items.sort_by_key(Item::id);
                let views = items.iter().map(|item| self.files_info(item, cx));
                Answer::now(FilesViews {
                    window: order.window,
                    views: views.collect::<Result<_>>()?,
                })
            }
            InWindow::Folder { path, go, view } => match (path, go) {
                (Some(path), None) => {
                    let order = Order {
                        focus: false,
                        ..order.clone()
                    };
                    let task = cx.spawn_in(w, async move |tabs, cx| {
                        let path = local(path);
                        let folder = cx
                            .background_spawn(async move { control::existing_folder(&path) })
                            .await?;
                        let (item, pane) =
                            go_to_folder(&tabs, folder, view, false, &order, cx).await?;
                        files_result(&tabs, &item, &pane, cx).await
                    });
                    Answer::later(task, cx)
                }
                (None, Some(step)) => self.change_files(view, w, cx, |v, w, cx| {
                    v.check_writing(w, cx)?;
                    v.go(step, cx)
                }),
                _ => Err(Failure::usage("Use a folder or --go WHERE.").into()),
            },
            InWindow::Follow {
                follow,
                session,
                view,
            } => {
                ensure!(
                    session.is_none() || follow == FilesFollow::Session,
                    Failure::usage("--session needs WHAT session.")
                );
                let follow = match follow {
                    FilesFollow::Fixed => Follow::Fixed,
                    FilesFollow::Active => Follow::Active,
                    FilesFollow::Session => self.follow_session(session, cx)?,
                };
                self.change_files(view, w, cx, |v, w, cx| {
                    v.check_writing(w, cx)?;
                    v.follow_source(follow, cx);
                    Ok(())
                })
            }
            InWindow::Set {
                mode,
                sort,
                order: direction,
                folders_first,
                hidden,
                ignored,
                icon_size,
                columns,
                filter,
                editor,
                view,
            } => {
                let columns = columns.as_deref();
                let mut look =
                    LookChange::new(mode, sort.as_deref(), direction, icon_size, columns)?;
                look.folders_first = folders_first.map(|value| value.on());
                look.hidden = hidden.map(|value| value.on());
                look.ignored = ignored.map(|value| value.on());
                let editor = match editor.as_deref() {
                    None => None,
                    Some("recent") => Some(None),
                    Some(id) => {
                        let id = id.parse().ok();
                        let known = instances::target(id, cx).map(|(id, _)| id);
                        ensure!(
                            id.is_some() && id == known,
                            Failure::missing("No such Editor view. See editor list.")
                        );
                        Some(id)
                    }
                };
                self.change_files(view, w, cx, |v, w, cx| {
                    if filter.is_some() {
                        v.check_writing(w, cx)?;
                    }
                    v.set_look(look, cx);
                    if let Some(filter) = filter {
                        v.filter_names(&filter, w, cx);
                    }
                    if let Some(editor) = editor {
                        v.editor_target = editor;
                    }
                    Ok(())
                })
            }
            InWindow::Columns {} => Answer::now(Columns {
                columns: control::columns(),
            }),
            InWindow::Entries { from, limit, view } => {
                let limit = limit.unwrap_or(200);
                ensure!(
                    (1..=MOST).contains(&limit),
                    Failure::usage(format!("Use --limit from 1 to {MOST}."))
                );
                let (item, pane) = self.open_view(Kind::Files, view)?;
                let task = cx.spawn_in(w, async move |_, cx| {
                    settle(&pane, |v, _| v.files_ready(), cx).await?;
                    pane.read_with(cx, |v, _| {
                        let info = v.entries_info(item.id(), from.unwrap_or(0), limit);
                        ensure!(
                            info.total > 0 || v.is_visible(),
                            failed("This view is hidden. It lists files when it is shown. Use file show --focus.")
                        );
                        Ok(info)
                    })
                });
                Answer::later(task, cx)
            }
            InWindow::Expand { path, view } => {
                self.change_paths(view, vec![path], true, w, cx, |v, paths, cx| {
                    v.expand_folder(&paths[0], cx)
                })
            }
            InWindow::Collapse { path, view } => self.change_paths(
                view,
                path.into_iter().collect(),
                false,
                w,
                cx,
                |v, paths, cx| {
                    v.collapse_folder(paths.first().map(PathBuf::as_path), cx);
                    Ok(())
                },
            ),
            InWindow::Select { all, view, paths } => {
                ensure!(
                    !all || paths.is_empty(),
                    Failure::usage("Use paths or --all.")
                );
                self.change_paths(view, paths, false, w, cx, move |v, paths, cx| {
                    if all {
                        v.select_all(cx);
                        return Ok(());
                    }
                    v.select_paths(paths, cx)
                })
            }
            InWindow::Refresh { view } => self.change_files(view, w, cx, |v, _, cx| {
                v.refresh_view(cx);
                Ok(())
            }),
            InWindow::Properties {
                path,
                total,
                checksum,
            } => {
                let path = local(path);
                reading(move || control::describe(&path, total, checksum), cx)
            }
            InWindow::Checksum {
                algorithms,
                save,
                replace,
                paths,
            } => {
                let algorithms = checksums::algorithms(&algorithms)?;
                ensure!(
                    !replace || save.is_some(),
                    Failure::usage("--replace needs --save.")
                );
                let save = save.map(|list| (local(list), replace));
                let paths: Vec<_> = paths.into_iter().map(local).collect();
                reading(move || checksums::calculate(&paths, &algorithms, save), cx)
            }
            InWindow::VerifyChecksums { all, list, paths } => {
                let list = local(list);
                let paths: Vec<_> = paths.into_iter().map(local).collect();
                reading(move || checksums::verify(&list, &paths, all), cx)
            }
            InWindow::Rename {
                standard_folders,
                path,
                name,
            } => {
                let change = FileChange::Rename(name);
                self.change_on_disk(vec![path], change, standard_folders, order, w, cx)
            }
            InWindow::Move {
                standard_folders,
                to,
                paths,
            } => {
                let change = FileChange::Move(local(to));
                self.change_on_disk(paths, change, standard_folders, order, w, cx)
            }
            InWindow::Copy { to, paths } => {
                self.change_on_disk(paths, FileChange::Copy(local(to)), false, order, w, cx)
            }
            InWindow::Duplicate { paths } => {
                self.change_on_disk(paths, FileChange::Duplicate, false, order, w, cx)
            }
            InWindow::Trash {
                standard_folders,
                paths,
            } => self.change_on_disk(paths, FileChange::Trash, standard_folders, order, w, cx),
            InWindow::Extract {
                to,
                here,
                password,
                archive,
            } => {
                ensure!(
                    !here || to.is_none(),
                    Failure::usage("Choose one of --to and --here.")
                );
                let to = to.map(local);
                let password = password.map(|secret| secret.0);
                let plan = move |guard: &Guard| {
                    control::plan_extract(&local(archive), to.as_deref(), here, password, guard)
                };
                self.archive(plan, order, w, cx)
            }
            InWindow::Compress {
                name,
                format,
                level,
                password,
                hide_names,
                paths,
            } => {
                let paths: Vec<PathBuf> = paths.into_iter().map(local).collect();
                let password = password.map(|secret| secret.0);
                let format = format.unwrap_or(ArchiveFormat::Zip);
                let level = level.unwrap_or(CompressionLevel::Normal);
                let plan = move |guard: &Guard| {
                    control::plan_compress(&paths, name, format, level, password, hide_names, guard)
                };
                self.archive(plan, order, w, cx)
            }
        }
    }
}

/// Read files in the background. The end of the caller also stops it.
fn reading<T: serde::Serialize + Send + 'static>(
    job: impl FnOnce() -> Result<T, Failure> + Send + 'static,
    cx: &mut Context<Tabs>,
) -> Result<Answer> {
    let cancel = platform::process::CancelOnDrop::default();
    let flag = cancel.flag();
    let job = cx.background_spawn(async move { platform::process::cancelable(flag, job) });
    let task = cx.spawn(async move |_, _| {
        let _cancel = cancel;
        Ok(job.await?)
    });
    Answer::later(task, cx)
}

async fn files_result(
    tabs: &WeakEntity<Tabs>,
    item: &Item,
    pane: &Entity<Views>,
    cx: &mut AsyncWindowContext,
) -> Result<FilesView> {
    settle(pane, |v, _| v.files_ready(), cx).await?;
    tabs.update(cx, |tabs, cx| tabs.files_info(item, cx))?
}

/// Change the folder of a view and wait until it is there.
async fn go_to_folder(
    tabs: &WeakEntity<Tabs>,
    folder: PathBuf,
    view: Option<u64>,
    add: bool,
    order: &Order,
    cx: &mut AsyncWindowContext,
) -> Result<(Item, Entity<Views>)> {
    let target = folder.clone();
    let (item, pane) = tabs.update_in(cx, |tabs, w, cx| {
        if let Some(item) = tabs.find_view(Kind::Files, view)?
            && let Some(pane) = tabs.docks.panes.get(&item)
        {
            pane.view.read(cx).check_writing(w, cx)?;
        }
        let (item, pane) = if add {
            tabs.files_for_path(view, order, w, cx)?
        } else {
            tabs.open_view(Kind::Files, view)?
        };
        pane.update(cx, |v, cx| v.navigate(target, cx));
        anyhow::Ok((item, pane))
    })??;
    settle(&pane, |v, _| v.arrived(), cx).await?;
    pane.read_with(cx, |v, _| {
        ensure!(
            v.root() == folder,
            failed(
                v.notice
                    .clone()
                    .unwrap_or_else(|| { "The view did not go to this folder. Try again.".into() })
            )
        );
        Ok(())
    })?;
    Ok((item, pane))
}

async fn open_and_wait(
    tabs: &WeakEntity<Tabs>,
    path: PathBuf,
    place: Option<(usize, usize)>,
    keep: bool,
    view: Option<u64>,
    order: &Order,
    cx: &mut AsyncWindowContext,
) -> Result<Opened> {
    let (item, pane, focus) = tabs.update_in(cx, |tabs, w, cx| {
        let project = tabs.project_root(cx);
        let root = if path.starts_with(&project) {
            project
        } else {
            path.parent().unwrap_or(&path).to_owned()
        };
        let file = OpenFile {
            root,
            path: path.clone(),
            how: if keep { Open::Keep } else { Open::Preview },
            location: place.map(|(line, column)| (line, column - 1)),
        };
        tabs.open_file(file, view, order, w, cx)
    })??;
    settle(&pane, |v, _| v.document_ready(&focus), cx).await?;
    tabs.update_in(cx, |tabs, w, cx| {
        let shown = tabs.view_place(&item);
        pane.update(cx, |v, cx| {
            if let Some((line, column)) = place
                && column > 1
            {
                // The status bar counts characters. Links count bytes.
                v.refine_column(&focus, line, column, w, cx);
            }
            let info = v
                .document_info(&focus, &shown, cx)
                .ok_or_else(|| Failure::missing("The document was closed."))?;
            if info.shows == "message" {
                return Err(failed(info.error.unwrap_or_default()));
            }
            Ok(Opened {
                view: item.id(),
                kind: "editor".into(),
                path: path.to_string_lossy().into(),
                current: info.current,
                visible: info.visible,
            })
        })
    })?
}
