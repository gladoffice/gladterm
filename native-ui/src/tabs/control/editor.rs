//! `gladterm editor`
use super::{Answer, Order, file::local};
use crate::{
    chat_view::Folding,
    platform::process::CancelOnDrop,
    tabs::{Tabs, docks::Item},
    theme::Preferences,
    views::{
        self, Kind, Views,
        control::{self, Guard, Matches, Query, Spot, failed, settle, settle_within},
    },
};
use anyhow::{Result, ensure};
use gladterm_control::commands::{
    Code, Failure, FilePath, Nothing,
    editor::{DocumentInfo, Documents, Found, InWindow},
};
use gpui::{
    AsyncWindowContext, Context, Entity, FocusHandle, Task, WeakEntity, Window, prelude::*,
};
use std::{path::PathBuf, time::Duration};

/// A slow disk can take this long for one file.
const SAVING: Duration = Duration::from_secs(120);

pub(super) type DocumentId = (gpui::EntityId, FocusHandle);

/// The options that choose a document.
struct Which {
    file: Option<FilePath>,
    untitled: bool,
    view: Option<u64>,
    /// For commands that change the text or the file.
    guard: Option<Task<Result<Guard>>>,
    approved: Option<DocumentId>,
}

impl Which {
    fn new(file: Option<FilePath>, untitled: bool, view: Option<u64>) -> Result<Self> {
        ensure!(
            file.is_none() || !untitled,
            Failure::usage("Use a file or --untitled, not both.")
        );
        Ok(Self {
            file,
            untitled,
            view,
            guard: None,
            approved: None,
        })
    }

    /// An agent must not write the settings of GladTerm.
    fn writes(self, tabs: &Tabs, order: &Order, cx: &mut Context<Tabs>) -> Result<Self> {
        Ok(Self {
            guard: Some(tabs.guard(order, cx)?),
            approved: order.untitled.clone(),
            ..self
        })
    }

    /// For edits. The shown document can change before this command runs.
    fn named(file: Option<FilePath>, untitled: bool, view: Option<u64>) -> Result<Self> {
        ensure!(
            file.is_some() || untitled,
            Failure::usage("Name the open file, or use --untitled. See editor list.")
        );
        Self::new(file, untitled, view)
    }
}

/// How a command disturbs somebody in the same Editor.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    /// Works on any open document and leaves the cursor alone.
    Quiet,
    /// Moves the cursor or changes the text.
    Cursor,
    /// Shows the document first.
    Shown,
    /// Shows it and moves its cursor.
    ShownCursor,
}

/// A document in a view.
struct OpenDocument {
    item: Item,
    pane: Entity<Views>,
    focus: FocusHandle,
    path: Option<PathBuf>,
}

impl Tabs {
    /// An untitled document has no path to identify it across a permission question.
    pub(super) fn untitled_target(
        &self,
        request: &InWindow,
        cx: &Context<Self>,
    ) -> Result<Option<DocumentId>> {
        use InWindow::*;
        #[rustfmt::skip]
        let (file, untitled, view) = match request {
            Insert { file, untitled, view, .. }
            | Replace { file, untitled, view, .. }
            | Undo { file, untitled, view }
            | Redo { file, untitled, view }
            | Encoding { file, untitled, view, .. } => (file, *untitled, view),
            SaveAs { file, view, .. } => (file, true, view),
            _ => return Ok(None),
        };
        if file.is_some() || !untitled {
            return Ok(None);
        }
        let found = self.find_open(None, &Which::new(None, true, *view)?, cx)?;
        Ok(Some((found.pane.entity_id(), found.focus)))
    }

    fn find_open(
        &self,
        paths: Option<&[PathBuf]>,
        which: &Which,
        cx: &Context<Self>,
    ) -> Result<OpenDocument> {
        let found = |item, pane: Entity<Views>, focus| {
            let path = pane.read(cx).document_path(&focus);
            OpenDocument {
                item,
                pane,
                focus,
                path,
            }
        };
        if paths.is_none() && !which.untitled {
            let (item, pane) = self.open_view(Kind::Editor, which.view)?;
            let focus = pane.read(cx).current_document();
            return Ok(found(item, pane, focus));
        }
        let views = match which.view {
            Some(_) => vec![self.open_view(Kind::Editor, which.view)?],
            None => {
                let items = self.views_of(Kind::Editor).into_iter();
                items
                    .filter_map(|item| {
                        let pane = self.docks.panes.get(&item)?.view.clone();
                        Some((item, pane))
                    })
                    .collect()
            }
        };
        if which.untitled {
            let texts = views
                .iter()
                .filter(|(_, pane)| pane.read(cx).has_untitled(cx));
            ensure!(
                texts.count() < 2,
                Failure::usage(
                    "Several Editors have a document without a name. Choose one with --view."
                )
            );
        }
        let mut documents: Vec<_> = views
            .into_iter()
            .filter_map(|(item, pane)| {
                let focus = pane.read(cx).find_document(paths)?;
                Some(found(item, pane, focus))
            })
            .collect();
        if which.untitled {
            documents.sort_by_key(|found| !found.pane.read(cx).has_untitled(cx));
        }
        documents.into_iter().next().ok_or_else(|| {
            let what = match &which.file {
                Some(file) => format!("{} is not open.", file.0),
                None => "There is no document without a name.".into(),
            };
            Failure::missing(format!("{what} See editor list.")).into()
        })
    }

    /// Without --focus, nobody loses the document under the keyboard.
    fn check_use(
        &self,
        found: &OpenDocument,
        how: Use,
        focus: bool,
        w: &Window,
        cx: &Context<Self>,
    ) -> Result<()> {
        let current = found.pane.read(cx).current_document() == found.focus;
        let disturbs = match how {
            Use::Quiet => false,
            Use::Cursor => current,
            Use::Shown => !current,
            Use::ShownCursor => true,
        };
        let busy = disturbs && self.focused_views(w, cx).as_ref() == Some(&found.pane);
        ensure!(
            focus || !busy,
            failed(
                "Somebody works in this Editor. Try again later, or use --focus if the command has it."
            )
        );
        ensure!(
            !disturbs || !found.pane.read(cx).editor_composing(cx),
            failed("Somebody is writing with an input method. Try again later.")
        );
        Ok(())
    }

    fn document_result(&self, found: &OpenDocument, cx: &Context<Self>) -> Result<DocumentInfo> {
        let place = self.view_place(&found.item);
        let info = found.pane.read(cx).document_info(&found.focus, &place, cx);
        info.ok_or_else(|| Failure::missing("The document was closed.").into())
    }

    /// Run a change of one document, then answer with its state.
    fn edit_document(
        &mut self,
        which: Which,
        how: Use,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Views, &FocusHandle, &mut Window, &mut Context<Views>) -> Result<()>
        + 'static,
    ) -> Result<Answer> {
        let focus = order.focus;
        let task = cx.spawn_in(w, async move |tabs, cx| {
            let found = reach(&tabs, which, how, focus, cx).await?;
            work(&tabs, &found, how, focus, cx, change)?;
            document_answer(&tabs, &found, cx).await
        });
        Answer::later(task, cx)
    }

    fn fold_document(
        &mut self,
        which: Which,
        what: Folding,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let (focus, how) = (order.focus, Use::ShownCursor);
        let task = cx.spawn_in(w, async move |tabs, cx| {
            let found = reach(&tabs, which, how, focus, cx).await?;
            let before = work(&tabs, &found, how, focus, cx, |v, focus, w, cx| {
                v.fold_document(focus, what, w, cx)
            })?;
            settle(&found.pane, |v, cx| v.folds_ready(&found.focus, cx), cx).await?;
            found
                .pane
                .read_with(cx, |v, cx| v.check_folds(&found.focus, what, before, cx))?;
            document_answer(&tabs, &found, cx).await
        });
        Answer::later(task, cx)
    }

    fn search_document(
        &mut self,
        which: Which,
        how: Use,
        query: Query,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let focus = order.focus;
        let task = cx.spawn_in(w, async move |tabs, cx| {
            let found = reach(&tabs, which, how, focus, cx).await?;
            let matches = search(&tabs, &found, how, focus, query, cx).await?;
            Ok(Found {
                view: found.item.id(),
                matches: matches.count,
                limited: matches.limited,
                line: matches.line,
                column: matches.column,
            })
        });
        Answer::later(task, cx)
    }

    pub(super) fn editor_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        match request {
            InWindow::List {} => {
                let mut items = self.views_of(Kind::Editor);
                items.sort_by_key(Item::id);
                let mut documents = Vec::new();
                for item in items {
                    if let Some(pane) = self.docks.panes.get(&item) {
                        let place = self.view_place(&item);
                        documents.extend(pane.view.read(cx).documents_info(&place, cx));
                    }
                }
                Answer::now(Documents {
                    window: order.window,
                    wrap: cx.global::<Preferences>().editor_wrap,
                    documents,
                })
            }
            InWindow::Show {
                file,
                untitled,
                view,
            } => {
                let which = Which::new(file, untitled, view)?;
                if which.file.is_none() && !untitled {
                    let (item, pane) = self.reveal_view(Kind::Editor, view, order, w, cx)?;
                    let focus = pane.read(cx).current_document();
                    let found = OpenDocument {
                        item,
                        pane,
                        focus,
                        path: None,
                    };
                    let task = cx.spawn_in(w, async move |tabs, cx| {
                        document_answer(&tabs, &found, cx).await
                    });
                    return Answer::later(task, cx);
                }
                self.edit_document(which, Use::Shown, order, w, cx, |_, _, _, _| Ok(()))
            }
            InWindow::Goto {
                line,
                column,
                file,
                untitled,
                view,
            } => {
                ensure!(
                    line > 0 && column != Some(0),
                    Failure::usage("Lines and columns start at 1.")
                );
                let which = Which::new(file, untitled, view)?;
                let (focus, how) = (order.focus, Use::ShownCursor);
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let found = reach(&tabs, which, how, focus, cx).await?;
                    work(&tabs, &found, how, focus, cx, |v, focus, w, cx| {
                        v.go_to(focus, line, column.unwrap_or(1), w, cx)
                    })?;
                    let ready = |v: &Views, _: &gpui::App| v.document_ready(&found.focus);
                    let waited = !found.pane.read_with(cx, ready);
                    let ready = settle(&found.pane, ready, cx).await?;
                    let done = found
                        .pane
                        .update(cx, |v, _| v.finish_jump(&found.focus, waited, ready));
                    done?;
                    document_answer(&tabs, &found, cx).await
                });
                Answer::later(task, cx)
            }
            InWindow::Select {
                from,
                to,
                all,
                next_occurrence,
                occurrences,
                file,
                untitled,
                view,
            } => {
                let ways = [from.is_some(), all, next_occurrence, occurrences];
                ensure!(
                    ways.into_iter().filter(|way| *way).count() == 1,
                    Failure::usage(
                        "Use FROM, --all, --next-occurrence or --occurrences, and only one of them."
                    )
                );
                let which = Which::new(file, untitled, view)?;
                if occurrences {
                    let focus = order.focus;
                    let how = Use::ShownCursor;
                    let task = cx.spawn_in(w, async move |tabs, cx| {
                        let found = reach(&tabs, which, how, focus, cx).await?;
                        let query = work(&tabs, &found, how, focus, cx, |v, focus, w, cx| {
                            v.select_occurrence(focus, true, w, cx)
                        })?;
                        if let Some(query) = query {
                            search(&tabs, &found, how, focus, query, cx).await?;
                        }
                        document_answer(&tabs, &found, cx).await
                    });
                    return Answer::later(task, cx);
                }
                self.edit_document(
                    which,
                    Use::ShownCursor,
                    order,
                    w,
                    cx,
                    move |v, focus, w, cx| match from {
                        Some(from) => v.select_span(focus, &from, to.as_deref(), w, cx),
                        None if all => v.select_text(focus, w, cx),
                        None => v.select_occurrence(focus, false, w, cx).map(|_| ()),
                    },
                )
            }
            InWindow::Find {
                text,
                previous,
                all,
                ignore_case,
                word,
                regex,
                in_selection,
                file,
                untitled,
                view,
            } => {
                ensure!(
                    !all || !previous,
                    Failure::usage("Use --previous or --all, not both.")
                );
                let query = Query {
                    text,
                    new: None,
                    previous,
                    all,
                    ignore_case,
                    word,
                    regex,
                    in_selection,
                };
                let which = Which::new(file, untitled, view)?;
                self.search_document(which, Use::ShownCursor, query, order, w, cx)
            }
            InWindow::Replace {
                text,
                new,
                all,
                ignore_case,
                word,
                regex,
                in_selection,
                file,
                untitled,
                view,
            } => {
                let query = Query {
                    text,
                    new: Some(new),
                    previous: false,
                    all,
                    ignore_case,
                    word,
                    regex,
                    in_selection,
                };
                let which = Which::named(file, untitled, view)?.writes(self, order, cx)?;
                self.search_document(which, Use::Cursor, query, order, w, cx)
            }
            InWindow::Insert {
                text,
                line,
                column,
                end,
                file,
                untitled,
                view,
            } => {
                ensure!(!text.is_empty(), Failure::usage("TEXT is empty."));
                ensure!(
                    line != Some(0) && column != Some(0),
                    Failure::usage("Lines and columns start at 1.")
                );
                let spot = match (line, column, end) {
                    (None, None, false) => Spot::Cursor,
                    (Some(line), column, false) => Spot::At(line, column.unwrap_or(1)),
                    (None, None, true) => Spot::End,
                    _ => {
                        let message = "Use --line, also with --column, or --end.";
                        return Err(Failure::usage(message).into());
                    }
                };
                let which = Which::named(file, untitled, view)?.writes(self, order, cx)?;
                self.edit_document(which, Use::Cursor, order, w, cx, move |v, focus, w, cx| {
                    v.insert_text(focus, &text, spot, w, cx)
                })
            }
            InWindow::Undo {
                file,
                untitled,
                view,
            } => {
                let which = Which::named(file, untitled, view)?.writes(self, order, cx)?;
                self.edit_document(which, Use::Cursor, order, w, cx, |v, focus, w, cx| {
                    v.step_edits(focus, false, w, cx)
                })
            }
            InWindow::Redo {
                file,
                untitled,
                view,
            } => {
                let which = Which::named(file, untitled, view)?.writes(self, order, cx)?;
                self.edit_document(which, Use::Cursor, order, w, cx, |v, focus, w, cx| {
                    v.step_edits(focus, true, w, cx)
                })
            }
            InWindow::Fold {
                line,
                all,
                level,
                file,
                untitled,
                view,
            } => {
                let what = match (line, all, level) {
                    (line, false, None) if line != Some(0) => Folding::Fold(line),
                    (None, true, None) => Folding::FoldAll,
                    (None, false, Some(level @ 1..)) => Folding::Level(level),
                    _ => {
                        let message = "Use only one of LINE, --all and --level. They start at 1.";
                        return Err(Failure::usage(message).into());
                    }
                };
                self.fold_document(Which::new(file, untitled, view)?, what, order, w, cx)
            }
            InWindow::Unfold {
                line,
                all,
                file,
                untitled,
                view,
            } => {
                ensure!(
                    line != Some(0) && !(all && line.is_some()),
                    Failure::usage("Use LINE, from 1, or --all.")
                );
                let what = if all {
                    Folding::UnfoldAll
                } else {
                    Folding::Unfold(line)
                };
                self.fold_document(Which::new(file, untitled, view)?, what, order, w, cx)
            }
            InWindow::Set {
                file,
                wrap,
                preview,
                language,
                zoom,
                page,
                untitled,
                view,
            } => {
                let which = Which::new(file, untitled, view)?;
                // These put something else under the keyboard.
                let how = if page.is_some() || preview.is_some() {
                    Use::ShownCursor
                } else {
                    Use::Shown
                };
                self.edit_document(which, how, order, w, cx, move |v, focus, w, cx| {
                    if let Some(language) = language {
                        v.set_language(focus, &language, cx)?;
                    }
                    if let Some(preview) = preview {
                        v.set_preview(preview.on(), cx)?;
                    }
                    if let Some(zoom) = zoom {
                        v.zoom_picture(&zoom, w, cx)?;
                    }
                    if let Some(page) = page {
                        v.turn_page(&page, cx)?;
                    }
                    if let Some(wrap) = wrap {
                        Views::wrap_lines(wrap.on(), cx)?;
                    }
                    Ok(())
                })
            }
            InWindow::Play { file, at, view } => {
                let which = Which::new(file, false, view)?;
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let found = reach(&tabs, which, Use::Shown, false, cx).await?;
                    let from = work(&tabs, &found, Use::Shown, false, cx, |v, _, _, cx| {
                        v.play_from(at, cx)
                    })?;
                    views::player::started(&found.pane, &found.focus, from, cx).await?;
                    document_answer(&tabs, &found, cx).await
                });
                Answer::later(task, cx)
            }
            InWindow::Pause { file, view } => {
                let which = Which::new(file, false, view)?;
                self.edit_document(which, Use::Shown, order, w, cx, |v, _, _, cx| {
                    v.sound_length()?;
                    views::player::wish(None, cx);
                    v.pause_sound(cx);
                    Ok(())
                })
            }
            InWindow::Encoding {
                encoding,
                convert,
                file,
                untitled,
                view,
            } => {
                let which = Which::named(file, untitled, view)?.writes(self, order, cx)?;
                let how = if convert {
                    Use::Quiet
                } else {
                    Use::ShownCursor
                };
                self.edit_document(which, how, order, w, cx, move |v, focus, _, cx| {
                    v.set_encoding(focus, &encoding, convert, cx)
                })
            }
            InWindow::Picture { file, view } => {
                let which = Which::new(file, false, view)?;
                let focus = order.focus;
                let how = Use::ShownCursor;
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let found = reach(&tabs, which, how, focus, cx).await?;
                    work(&tabs, &found, how, focus, cx, |v, _, _, cx| {
                        v.start_picture(cx)
                    })?;
                    let ready = settle(&found.pane, |v, _| v.picture_ready(), cx).await?;
                    // Another document in its place ends this.
                    (found.pane).read_with(cx, |v, _| v.check_shown(&found.focus))?;
                    ensure!(
                        ready,
                        Failure::new(
                            Code::Timeout,
                            "Loading takes long and goes on. See editor list."
                        )
                    );
                    let info = document_answer(&tabs, &found, cx).await?;
                    match info.shows.as_str() {
                        "picture" => Ok(info),
                        "message" => Err(failed(info.error.unwrap_or_default())),
                        _ => Err(failed("The picture did not open for editing. Try again.")),
                    }
                });
                Answer::later(task, cx)
            }
            InWindow::Save { file, view } => {
                let which = Which::new(Some(file), false, view)?.writes(self, order, cx)?;
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let found = reach(&tabs, which, Use::Quiet, false, cx).await?;
                    let started = work(&tabs, &found, Use::Quiet, false, cx, |v, focus, _, cx| {
                        v.save_document(focus, cx)
                    })?;
                    if started {
                        let saved = |v: &Views, _: &gpui::App| v.document_saved(&found.focus);
                        if !settle_within(SAVING, &found.pane, saved, cx).await? {
                            return Err(Failure::new(
                                Code::Timeout,
                                "Saving takes long and goes on. See editor list.",
                            )
                            .into());
                        }
                        let error = found.pane.read_with(cx, |v, _| v.save_error(&found.focus));
                        if let Some(error) = error {
                            return Err(failed(error));
                        }
                    }
                    document_answer(&tabs, &found, cx).await
                });
                Answer::later(task, cx)
            }
            InWindow::SaveAs { path, file, view } => {
                let picture = file.is_some();
                let which = Which::new(file, !picture, view)?.writes(self, order, cx)?;
                // The copy of a picture opens in place of its original.
                let how = if picture {
                    Use::ShownCursor
                } else {
                    Use::Quiet
                };
                let path = local(path);
                let guard = self.guard(order, cx)?;
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let (guard, new) = (guard.await?, path.clone());
                    cx.background_spawn(async move { guard.check(&new) })
                        .await?;
                    let mut found = reach(&tabs, which, how, false, cx).await?;
                    let done = work(&tabs, &found, how, false, cx, |v, focus, _, cx| {
                        v.save_document_as(focus, &path, cx)
                    })?;
                    let result = done.recv().await.map_err(|_| {
                        Failure::new(Code::Unknown, "The Editor closed. Check the new file.")
                    })?;
                    result.map_err(failed)?;
                    if picture {
                        found.focus = found.pane.read_with(cx, |v, _| v.current_document());
                    }
                    document_answer(&tabs, &found, cx).await
                });
                Answer::later(task, cx)
            }
            InWindow::Revert {
                file,
                discard,
                view,
            } => {
                let which = Which::new(Some(file), false, view)?.writes(self, order, cx)?;
                self.edit_document(which, Use::Cursor, order, w, cx, move |v, focus, _, cx| {
                    v.revert_document(focus, discard, cx)
                })
            }
            InWindow::Close {
                file,
                untitled,
                view,
            } => {
                let which = Which::named(file, untitled, view)?;
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let found = reach(&tabs, which, Use::Cursor, false, cx).await?;
                    work(&tabs, &found, Use::Cursor, false, cx, |v, focus, w, cx| {
                        v.remove_document(focus, w, cx)
                    })?;
                    Ok(Nothing)
                });
                Answer::later(task, cx)
            }
            InWindow::Reopen { view } => {
                let (item, pane) = self.open_view(Kind::Editor, view)?;
                let focus = pane.read(cx).current_document();
                let mut found = OpenDocument {
                    item,
                    pane,
                    focus,
                    path: None,
                };
                if order.focus {
                    self.check_free(cx)?;
                }
                self.check_use(&found, Use::ShownCursor, order.focus, w, cx)?;
                found.focus = found.pane.update(cx, |v, cx| v.reopen(cx))?;
                if order.focus {
                    self.open_tool(found.item.clone(), w, cx);
                }
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    document_answer(&tabs, &found, cx).await
                });
                Answer::later(task, cx)
            }
        }
    }
}

/// Find the document, show it if the command needs that, and let it load.
async fn reach(
    tabs: &WeakEntity<Tabs>,
    mut which: Which,
    how: Use,
    focus: bool,
    cx: &mut AsyncWindowContext,
) -> Result<OpenDocument> {
    let guard = match which.guard.take() {
        Some(guard) => Some(guard.await?),
        None => None,
    };
    let paths = match which.file.clone().map(local) {
        Some(path) => Some(
            cx.background_spawn(async move {
                // The file can be gone while its document is still open.
                let real = control::existing(&path).ok();
                [Some(path), real].into_iter().flatten().collect::<Vec<_>>()
            })
            .await,
        ),
        None => None,
    };
    let found = tabs.update_in(cx, |tabs, w, cx| {
        let found = tabs.find_open(paths.as_deref(), &which, cx)?;
        if let Some((pane, document)) = which.approved {
            ensure!(
                found.pane.entity_id() == pane && found.focus == document,
                failed("The untitled document changed. See editor list and try again.")
            );
        }
        tabs.check_use(&found, how, focus, w, cx)?;
        if focus {
            tabs.check_free(cx)?;
        }
        if matches!(how, Use::Shown | Use::ShownCursor) {
            let target = &found.focus;
            found.pane.update(cx, |v, cx| v.show_document(target, cx));
        }
        if focus {
            tabs.open_tool(found.item.clone(), w, cx);
        }
        anyhow::Ok(found)
    })??;
    if let (Some(guard), Some(path)) = (guard, found.path.clone()) {
        cx.background_spawn(async move { guard.check(&path) })
            .await?;
    }
    settle(&found.pane, |v, _| v.document_ready(&found.focus), cx).await?;
    Ok(found)
}

/// Change the document after checking again that it is the same one.
fn work<T>(
    tabs: &WeakEntity<Tabs>,
    found: &OpenDocument,
    how: Use,
    focus: bool,
    cx: &mut AsyncWindowContext,
    change: impl FnOnce(&mut Views, &FocusHandle, &mut Window, &mut Context<Views>) -> Result<T>,
) -> Result<T> {
    tabs.update_in(cx, |tabs, w, cx| {
        tabs.document_result(found, cx)?;
        ensure!(
            found.pane.read(cx).document_path(&found.focus) == found.path,
            failed("The file of this document was moved. See editor list and try again.")
        );
        if matches!(how, Use::Shown | Use::ShownCursor) {
            found.pane.read(cx).check_shown(&found.focus)?;
        }
        tabs.check_use(found, how, focus, w, cx)?;
        found
            .pane
            .update(cx, |v, cx| change(v, &found.focus, w, cx))
    })?
}

async fn search(
    tabs: &WeakEntity<Tabs>,
    found: &OpenDocument,
    how: Use,
    focus: bool,
    query: Query,
    cx: &mut AsyncWindowContext,
) -> Result<Matches> {
    let scan = work(tabs, found, how, focus, cx, |v, focus, _, cx| {
        v.start_search(focus, query, cx)
    })?;
    // The end of the caller also stops the search.
    let cancel = CancelOnDrop::default();
    let flag = cancel.flag();
    let scanned = cx.background_spawn(async move { scan.run(&flag) }).await;
    work(tabs, found, how, focus, cx, |v, focus, w, cx| {
        v.finish_search(focus, scanned, w, cx)
    })
}

async fn document_answer(
    tabs: &WeakEntity<Tabs>,
    found: &OpenDocument,
    cx: &mut AsyncWindowContext,
) -> Result<DocumentInfo> {
    settle(&found.pane, |v, _| v.document_ready(&found.focus), cx).await?;
    tabs.update(cx, |tabs, cx| tabs.document_result(found, cx))?
}
