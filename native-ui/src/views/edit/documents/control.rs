//! What commands need from the documents of an Editor. A focus handle names a
//! document, because it stays with it in a tab behind and after a move.
use super::super::{
    Waiting,
    context::set_wrap,
    find_replace::{Action, Hit, Options, Refused, Search},
    language,
    picture::peers_idle,
    segment::Target,
    shared::Version,
};
use super::{Buffer, Edit, Load, Page, Parked, Views};
use crate::{
    chat_view::{Draft, Folding, TextEdit, lasting_folder},
    views::{
        OpenFile, View,
        control::{Place, failed},
        data::{Column, Encoding, Segment},
        inspection::Inspection,
    },
};
use anyhow::{Result, ensure};
use gladterm_control::commands::{Code, Failure, editor::DocumentInfo};
use gpui::{App, Context, Entity, FocusHandle, Window};
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// Arguments of `editor find` and `editor replace`.
pub(crate) struct Query {
    pub text: String,
    /// The replacement of `replace`.
    pub new: Option<String>,
    pub previous: bool,
    pub all: bool,
    pub ignore_case: bool,
    pub word: bool,
    pub regex: bool,
    pub in_selection: bool,
}

/// Where `editor insert` puts its text.
#[derive(Clone, Copy)]
pub(crate) enum Spot {
    Cursor,
    /// Line and column from 1.
    At(usize, usize),
    End,
}

/// A search on a copy of the text, for a background thread.
pub(crate) struct Scan {
    code: Entity<Draft>,
    file: crop::Rope,
    version: Version,
    search: Search,
}

pub(crate) struct Scanned(Scan, Result<Option<Hit>, Refused>);

/// The first match and the number of matches.
pub(crate) struct Matches {
    pub count: usize,
    pub limited: bool,
    pub line: usize,
    pub column: usize,
}

impl Scan {
    pub fn run(self, cancel: &AtomicBool) -> Scanned {
        let result = self.search.scan(&self.file, cancel);
        Scanned(self, result)
    }
}

/// `LINE` or `LINE:COLUMN`, from 1.
pub(crate) fn parse_place(text: &str) -> Result<(usize, Option<usize>), Failure> {
    let (line, column) = match text.split_once(':') {
        Some((line, column)) => (line, Some(column)),
        None => (text, None),
    };
    let number = |text: &str| text.parse().ok().filter(|n| *n > 0);
    let place = number(line).and_then(|line| match column {
        Some(column) => Some((line, Some(number(column)?))),
        None => Some((line, None)),
    });
    place.ok_or_else(|| Failure::usage(format!("Use LINE or LINE:COLUMN from 1, not {text:?}.")))
}

fn offset(draft: &Draft, line: usize, column: usize) -> Result<usize, Failure> {
    draft
        .offset_of(line, column)
        .ok_or_else(|| Failure::usage(format!("Use a line from 1 to {}.", draft.line_count())))
}

fn unloaded() -> anyhow::Error {
    failed("This document is not loaded. Use editor show with --focus first.")
}

fn unsaved() -> anyhow::Error {
    failed("This document has unsaved edits. Use editor save first, or editor revert --discard.")
}

impl Views {
    fn document_index(&self, focus: &FocusHandle) -> Option<usize> {
        self.documents.others.iter().position(|p| p.focus == *focus)
    }

    pub(in crate::views::edit) fn edit_of(&self, focus: &FocusHandle) -> Option<&Edit> {
        if self.editor_focus == *focus {
            return self.current_edit();
        }
        self.documents.others[self.document_index(focus)?].edit()
    }

    fn is_current(&self, focus: &FocusHandle) -> bool {
        self.editor_focus == *focus
    }

    /// The document with one of these paths, or the one without a name.
    pub(crate) fn find_document(&self, paths: Option<&[PathBuf]>) -> Option<FocusHandle> {
        let named = |path: Option<&Path>| match (paths, path) {
            (Some(paths), Some(path)) => paths.iter().any(|other| other == path),
            (None, None) => true,
            _ => false,
        };
        if named(self.file.as_deref()) {
            return Some(self.editor_focus.clone());
        }
        let mut parked = self.documents.others.iter();
        parked
            .find(|p| named(p.path.as_deref()))
            .map(|p| p.focus.clone())
    }

    pub(crate) fn has_document(&self, path: &Path) -> bool {
        self.find_document(Some(&[path.to_owned()])).is_some()
    }

    /// The document without a name holds text.
    pub(crate) fn has_untitled(&self, cx: &App) -> bool {
        self.dirty_edits(cx).any(|(path, _, _)| path.is_none())
    }

    /// Some commands work with the document that is shown, whichever it is.
    pub(crate) fn check_shown(&self, focus: &FocusHandle) -> Result<()> {
        ensure!(
            self.is_current(focus),
            failed("The Editor shows another document now. Try again.")
        );
        Ok(())
    }

    pub(crate) fn current_document(&self) -> FocusHandle {
        self.editor_focus.clone()
    }

    pub(crate) fn document_path(&self, focus: &FocusHandle) -> Option<PathBuf> {
        self.location_of(focus).map(|(_, path)| path)
    }

    pub(crate) fn document_protected(&self, focus: &FocusHandle, cx: &App) -> bool {
        self.edit_of(focus).is_some_and(|edit| edit.protected(cx))
    }

    pub(crate) fn document_saving(&self, focus: &FocusHandle) -> bool {
        let edit = self.edit_of(focus);
        edit.is_some_and(|edit| edit.document.saving.get())
    }

    pub(crate) fn document_error(&self, focus: &FocusHandle) -> Option<&str> {
        self.edit_of(focus)?.error.as_deref()
    }

    /// Nothing is loading for this document. A tab behind loads when it is shown.
    pub(crate) fn document_ready(&self, focus: &FocusHandle) -> bool {
        !self.is_current(focus)
            || (!self.visible || !matches!(self.page, None | Some(Load::Pending { .. })))
                && self.current_edit().is_none_or(|edit| edit.paging.is_none())
    }

    pub(crate) fn document_saved(&self, focus: &FocusHandle) -> bool {
        self.edit_of(focus)
            .is_none_or(|edit| !edit.document.saving.get())
    }

    /// `editor picture` found an answer.
    pub(crate) fn picture_ready(&self) -> bool {
        self.documents.check.is_none()
    }

    /// The page is there and has the latest version of its file.
    pub(crate) fn settled(&self) -> bool {
        self.picture_ready() && !matches!(self.page, None | Some(Load::Pending { .. }))
    }

    /// All documents in the order of their tabs.
    pub(crate) fn documents_info(&self, place: &Place, cx: &App) -> Vec<DocumentInfo> {
        let (before, after) = self.documents.others.split_at(self.documents.active);
        let before = before.iter().map(|p| self.parked_info(p, place, cx));
        let after = after.iter().map(|p| self.parked_info(p, place, cx));
        before
            .chain(std::iter::once(self.shown_info(place, cx)))
            .chain(after)
            .collect()
    }

    pub(crate) fn document_info(
        &self,
        focus: &FocusHandle,
        place: &Place,
        cx: &App,
    ) -> Option<DocumentInfo> {
        if self.is_current(focus) {
            return Some(self.shown_info(place, cx));
        }
        let parked = &self.documents.others[self.document_index(focus)?];
        Some(self.parked_info(parked, place, cx))
    }

    fn shown_info(&self, place: &Place, cx: &App) -> DocumentInfo {
        let (page, message) = match &self.page {
            Some(Load::Ready(page)) => (Some(page), None),
            Some(Load::Message(message)) => (None, Some(message)),
            _ => (None, None),
        };
        let preview = self.show_preview
            && (self.markdown_text(cx).is_some()
                || page.is_some_and(|page| page.inspection().is_some_and(|i| i.mode().is_some())));
        let mut info = self.info(self.file.as_deref(), page, preview, place, cx);
        info.current = true;
        self.describe_sound(&mut info);
        if let Some(message) = message {
            info.shows = "message".into();
            info.error = Some(message.clone());
        }
        info
    }

    fn parked_info(&self, parked: &Parked, place: &Place, cx: &App) -> DocumentInfo {
        let page = parked.page.as_ref();
        self.info(parked.path.as_deref(), page, parked.show_preview, place, cx)
    }

    fn info(
        &self,
        path: Option<&Path>,
        page: Option<&Page>,
        preview: bool,
        place: &Place,
        cx: &App,
    ) -> DocumentInfo {
        let mut info = DocumentInfo {
            view: place.view,
            tab: place.tab,
            dock: place.dock.clone(),
            visible: place.visible,
            path: path.map(|path| path.to_string_lossy().into_owned()),
            temporary: path.is_some() && self.documents.preview.as_deref() == path,
            shows: "unloaded".into(),
            ..DocumentInfo::default()
        };
        let Some(page) = page else { return info };
        info.shows = match page {
            Page::Preview(page) if page.doc.binary => "hex",
            Page::Preview(_) => "text",
            Page::Editor(edit) => match &edit.buffer {
                Buffer::Code(_) => "text",
                Buffer::Hex(_) => "hex",
                Buffer::Image(_) => "picture",
            },
        }
        .into();
        if preview {
            info.shows = "preview".into();
        }
        if let Some(Inspection::Media { page, total, .. }) = page.inspection() {
            (info.page, info.pages) = (Some(*page), Some(*total));
        }
        let Page::Editor(edit) = page else {
            return info;
        };
        info.unsaved = edit.dirty(cx);
        info.temporary &= !info.unsaved;
        info.saving = edit.document.saving.get();
        info.error.clone_from(&edit.error);
        if let Some(page) = edit.document.original.borrow().page {
            (info.page_start, info.size) = (Some(page.start), Some(page.total));
        }
        if let Buffer::Code(code) = &edit.buffer {
            let code = code.read(cx);
            let (line, column) = code.line_column();
            (info.line, info.column) = (Some(line), Some(column));
            info.lines = Some(code.line_count());
            info.selected = code.file_selection().len();
            info.folds = code.folds();
            // The colors of a chosen language follow in the background.
            let (chosen, active) = code.code_language();
            info.language = Some(chosen.unwrap_or(active).into());
            info.encoding = Some(edit.document.encoding.get().label().into());
        }
        info
    }

    /// Show a file, or add its tab behind the document that somebody edits.
    pub(crate) fn open_document(
        &mut self,
        file: OpenFile,
        behind: bool,
        cx: &mut Context<Self>,
    ) -> Result<FocusHandle> {
        if !behind {
            self.receive_file(file, cx);
            return Ok(self.editor_focus.clone());
        }
        if self.file.as_ref() == Some(&file.path) {
            ensure!(
                file.location.is_none(),
                failed("Somebody is in this file. Add --focus to move the cursor.")
            );
            return Ok(self.editor_focus.clone());
        }
        crate::views::recent_files::remember(&file.path);
        let others = &mut self.documents.others;
        let known = others
            .iter_mut()
            .find(|p| p.path.as_ref() == Some(&file.path));
        if let Some(tab) = known {
            if let (Some((line, column)), Some(Page::Editor(edit))) = (file.location, &tab.page)
                && let Buffer::Code(code) = &edit.buffer
                && edit.document.original.borrow().page.is_none()
            {
                code.update(cx, |code, cx| code.jump_to_location(line, column, cx));
                tab.show_preview = false;
            } else {
                tab.location = file.location;
            }
            let focus = tab.focus.clone();
            cx.notify();
            return Ok(focus);
        }
        let closed = &mut self.documents.closed;
        closed.retain(|(_, path)| *path != file.path);
        let focus = cx.focus_handle();
        self.documents.others.push(Parked {
            path: Some(file.path),
            root: file.root,
            page: None,
            focus: focus.clone(),
            viewport: Default::default(),
            show_preview: false,
            location: file.location,
        });
        cx.notify();
        Ok(focus)
    }

    /// Give the page of this Editor to a document that is open.
    pub(crate) fn show_document(&mut self, focus: &FocusHandle, cx: &mut Context<Self>) {
        self.select_buffer(focus, cx);
        cx.notify();
    }

    fn code_of(&self, focus: &FocusHandle, cx: &App) -> Result<Entity<Draft>> {
        let edit = self.edit_of(focus).ok_or_else(unloaded)?;
        ensure!(
            !edit.composing(cx),
            failed("Somebody is writing with an input method. Try again later.")
        );
        match &edit.buffer {
            Buffer::Code(code) => Ok(code.clone()),
            _ => Err(failed("This document is not text.")),
        }
    }

    /// The source of a document whose cursor moves.
    fn show_source(&mut self, focus: &FocusHandle) {
        if self.is_current(focus) {
            self.show_preview = false;
        }
    }

    pub(crate) fn go_to(
        &mut self,
        focus: &FocusHandle,
        line: usize,
        column: usize,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let code = self.code_of(focus, cx)?;
        let paged = self
            .edit_of(focus)
            .is_some_and(|edit| edit.document.original.borrow().page.is_some());
        if paged {
            ensure!(self.is_current(focus), unloaded());
            ensure!(!self.document_protected(focus, cx), unsaved());
            self.request_segment(Target::Location(line, Column::Characters(column - 1)), cx);
            return Ok(());
        }
        let at = offset(code.read(cx), line, column)?;
        code.update(cx, |code, cx| {
            code.apply_search(at..at, None, Vec::new(), w, cx);
        });
        self.show_source(focus);
        cx.notify();
        Ok(())
    }

    /// After a jump that was started: why the cursor is not at its new place.
    /// A late jump must not move the cursor below the next command.
    pub(crate) fn finish_jump(
        &mut self,
        focus: &FocusHandle,
        waited: bool,
        ready: bool,
    ) -> Result<()> {
        // A document in a tab behind moves its cursor when it is shown. One that
        // went there while it was loading forgot the jump.
        if !self.is_current(focus) {
            return if waited {
                self.check_shown(focus)
            } else {
                Ok(())
            };
        }
        let edit = match &mut self.page {
            Some(Load::Ready(Page::Editor(edit))) => Some(edit),
            _ => None,
        };
        if !ready {
            self.documents.location = None;
            if let Some(edit) = edit {
                edit.paging = None;
            }
            let message = "The file takes long to load. The cursor did not move. Try again.";
            return Err(Failure::new(Code::Timeout, message).into());
        }
        // Only a large file loads another part, which can fail.
        let error = edit
            .filter(|edit| edit.document.original.borrow().page.is_some())
            .and_then(|edit| edit.error.clone());
        error.map_or(Ok(()), |error| Err(failed(error)))
    }

    pub(crate) fn select_span(
        &mut self,
        focus: &FocusHandle,
        from: &str,
        to: Option<&str>,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let code = self.code_of(focus, cx)?;
        let draft = code.read(cx);
        let missing = |line| {
            Failure::usage(format!(
                "There is no line {line}. The last one is {}.",
                draft.line_count()
            ))
        };
        let (line, column) = parse_place(from)?;
        let start = draft
            .offset_of(line, column.unwrap_or(1))
            .ok_or_else(|| missing(line))?;
        let (last, column) = to.map_or(Ok((line, None)), parse_place)?;
        let end = match column {
            Some(column) => draft.offset_of(last, column),
            None => draft.line_span(last).map(|span| span.end),
        };
        let end = end.ok_or_else(|| missing(last))?;
        ensure!(start <= end, Failure::usage("TO is before FROM."));
        code.update(cx, |code, cx| {
            code.apply_search(start..end, None, Vec::new(), w, cx);
        });
        self.show_source(focus);
        cx.notify();
        Ok(())
    }

    pub(crate) fn select_text(
        &mut self,
        focus: &FocusHandle,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let code = self.code_of(focus, cx)?;
        code.update(cx, |code, cx| code.edit(TextEdit::SelectAll, w, cx));
        self.show_source(focus);
        cx.notify();
        Ok(())
    }

    /// Select the next occurrence, or return a search for all of them.
    pub(crate) fn select_occurrence(
        &mut self,
        focus: &FocusHandle,
        all: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Query>> {
        let code = self.code_of(focus, cx)?;
        self.show_source(focus);
        code.update(cx, |code, cx| code.select_occurrence(all, w, cx));
        cx.notify();
        if !all {
            return Ok(None);
        }
        let text = code.read(cx).find_selection().ok_or_else(|| {
            failed("Select some text on one line first, for example with editor find.")
        })?;
        Ok(Some(Query {
            text,
            new: None,
            previous: false,
            all: true,
            ignore_case: false,
            word: false,
            regex: false,
            in_selection: false,
        }))
    }

    pub(crate) fn start_search(&self, focus: &FocusHandle, query: Query, cx: &App) -> Result<Scan> {
        ensure!(!query.text.is_empty(), Failure::usage("TEXT is empty."));
        ensure!(
            !query.text.contains(['\n', '\r']),
            Failure::usage("TEXT must be on one line.")
        );
        let code = self.code_of(focus, cx)?;
        let version = self.edit_of(focus).ok_or_else(unloaded)?.version(cx);
        let draft = code.read(cx);
        let file = draft.file().clone();
        let selection = draft.file_selection();
        ensure!(
            !query.in_selection || !selection.is_empty(),
            failed("Nothing is selected. Use editor select first.")
        );
        let action = match (&query.new, query.all, query.previous) {
            (Some(_), true, _) => Action::ReplaceAll,
            (Some(_), false, _) => Action::Replace,
            (None, true, _) => Action::SelectAll,
            (None, false, true) => Action::Previous,
            (None, false, false) => Action::Next,
        };
        let (scope, selection) = if query.in_selection {
            // Start at the edge of the selected text, not after it.
            let edge = if query.previous {
                selection.end
            } else {
                selection.start
            };
            (selection, edge..edge)
        } else {
            (0..file.byte_len(), selection)
        };
        let search = Search {
            query: query.text,
            options: Options {
                ignore_case: query.ignore_case,
                word: query.word,
                regex: query.regex,
            },
            action,
            replacement: query.new.unwrap_or_default(),
            scope,
            skip_empty: !query.in_selection && matches!(action, Action::Next | Action::Previous),
            selection,
        };
        Ok(Scan {
            version,
            file,
            search,
            code: code.clone(),
        })
    }

    pub(crate) fn finish_search(
        &mut self,
        focus: &FocusHandle,
        scanned: Scanned,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<Matches> {
        let Scanned(scan, result) = scanned;
        let hit = result
            .map_err(|refused| match refused {
                Refused::Pattern(e) => Failure::usage(format!("Invalid regular expression. {e}")),
                Refused::Group(reason) => Failure::usage(reason),
            })?
            .ok_or_else(|| failed("No matches."))?;
        let code = self.code_of(focus, cx)?;
        ensure!(
            code == scan.code
                && (self.edit_of(focus)).is_some_and(|edit| edit.version(cx) == scan.version),
            failed("The document changed during the search. Try again.")
        );
        let extra = hit.extra.unwrap_or_default();
        let count = hit.replaced.max(extra.len() + 1);
        code.update(cx, |code, cx| {
            code.apply_search(hit.selection.clone(), hit.change, extra, w, cx);
        });
        self.show_source(focus);
        cx.notify();
        let Range { start, .. } = hit.selection;
        let (line, column) = code.read(cx).line_column_at(start);
        Ok(Matches {
            count,
            limited: hit.limited,
            line,
            column,
        })
    }

    pub(crate) fn insert_text(
        &mut self,
        focus: &FocusHandle,
        text: &str,
        spot: Spot,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let code = self.code_of(focus, cx)?;
        let whole = (self.edit_of(focus)).is_some_and(|edit| edit.whole_text().is_some());
        ensure!(
            whole || matches!(spot, Spot::Cursor),
            failed(
                "Only a part of this large file is loaded. Use editor goto, then insert without a position."
            )
        );
        let at = match spot {
            Spot::Cursor => None,
            Spot::At(line, column) => Some(offset(code.read(cx), line, column)?),
            Spot::End => Some(code.read(cx).file().byte_len()),
        };
        code.update(cx, |code, cx| code.insert_code(at, text, w, cx));
        self.show_source(focus);
        cx.notify();
        Ok(())
    }

    pub(crate) fn step_edits(
        &mut self,
        focus: &FocusHandle,
        redo: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let code = self.code_of(focus, cx)?;
        let draft = code.read(cx);
        let (possible, edit) = if redo {
            (draft.can_redo(), TextEdit::Redo)
        } else {
            (draft.can_undo(), TextEdit::Undo)
        };
        let nothing = if redo { "redo" } else { "undo" };
        ensure!(possible, failed(format!("There is nothing to {nothing}.")));
        code.update(cx, |code, cx| code.edit(edit, w, cx));
        cx.notify();
        Ok(())
    }

    pub(crate) fn wrap_lines(wrap: bool, cx: &mut App) -> Result<()> {
        set_wrap(wrap, cx).map_err(failed)
    }

    pub(crate) fn set_language(
        &mut self,
        focus: &FocusHandle,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let language = language::named(name).ok_or_else(|| {
            Failure::usage(format!(
                "Unknown language {name:?}. Use a name from the language menu, Text or auto."
            ))
        })?;
        let code = self.code_of(focus, cx)?;
        code.update(cx, |code, cx| code.set_code_language(language, cx));
        cx.notify();
        Ok(())
    }

    /// Fold or unfold. Returns the number of folded blocks before.
    pub(crate) fn fold_document(
        &mut self,
        focus: &FocusHandle,
        what: Folding,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<usize> {
        let code = self.code_of(focus, cx)?;
        let before = code.read(cx).folds();
        if let Folding::Unfold(Some(line)) = what {
            ensure!(
                code.read(cx).folded(line),
                failed(format!("Line {line} is not folded."))
            );
        }
        code.update(cx, |code, cx| code.fold(what, w, cx));
        Ok(before)
    }

    /// `editor fold` found its blocks.
    pub(crate) fn folds_ready(&self, focus: &FocusHandle, cx: &App) -> bool {
        self.code_of(focus, cx)
            .map_or(true, |code| !code.read(cx).folding())
    }

    /// Check that `fold_document` folded something.
    pub(crate) fn check_folds(
        &self,
        focus: &FocusHandle,
        what: Folding,
        before: usize,
        cx: &App,
    ) -> Result<()> {
        let code = self.code_of(focus, cx)?;
        let code = code.read(cx);
        match what {
            Folding::Fold(Some(line)) => ensure!(
                code.folded(line),
                failed(format!("No block starts at line {line}."))
            ),
            Folding::Fold(None) => ensure!(
                code.folds() > before,
                failed("There is no open block around the cursor.")
            ),
            Folding::FoldAll => {
                ensure!(code.folds() > 0, failed("There is nothing to fold."));
            }
            _ => {}
        }
        Ok(())
    }

    /// Switch between the preview and the text or bytes, as in the toolbar.
    pub(crate) fn set_preview(&mut self, preview: bool, cx: &mut Context<Self>) -> Result<()> {
        if !preview {
            self.show_preview = false;
            cx.notify();
            return Ok(());
        }
        if self.markdown_text(cx).is_none() {
            let Some(Load::Ready(page)) = &self.page else {
                return Err(unloaded());
            };
            ensure!(
                page.inspection().is_some_and(|i| i.mode().is_some()),
                failed("This document has no preview.")
            );
            ensure!(!self.current_protected(cx), unsaved());
        }
        self.show_preview = true;
        cx.notify();
        Ok(())
    }

    pub(crate) fn zoom_picture(
        &mut self,
        zoom: &str,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let size = match &self.page {
            Some(Load::Ready(page)) if self.show_preview => match page.inspection() {
                Some(Inspection::Image(image) | Inspection::Media { image, .. }) => image.size(),
                Some(Inspection::Video(video, _)) => Some(video.shown()),
                _ => None,
            },
            _ => None,
        };
        let size = size.ok_or_else(|| failed("This document shows no picture."))?;
        ensure!(
            self.viewport.show(zoom, 1. / w.scale_factor(), size),
            Failure::usage("Use --zoom width, pane, or a percentage from 1 to 6400.")
        );
        cx.notify();
        Ok(())
    }

    /// Turn the pages of a PDF or of a large file.
    pub(crate) fn turn_page(&mut self, page: &str, cx: &mut Context<Self>) -> Result<()> {
        ensure!(!self.current_protected(cx), unsaved());
        let Some(Load::Ready(shown)) = &self.page else {
            return Err(unloaded());
        };
        if let Some(Inspection::Media {
            page: now, total, ..
        }) = shown.inspection()
        {
            let (now, total) = (*now, *total);
            let target = match page {
                "first" => 1,
                "previous" => now - 1,
                "next" => now + 1,
                "last" => total,
                number => number.parse().unwrap_or(0),
            };
            ensure!(
                (1..=total).contains(&target),
                Failure::usage(format!("Use a page from 1 to {total}."))
            );
            if target != now {
                self.load_page(View::Pdf(target), cx);
                cx.notify();
            }
            return Ok(());
        }
        let large = match shown {
            Page::Editor(edit) => edit.document.original.borrow().page,
            Page::Preview(_) => None,
        };
        let large = large.ok_or_else(|| failed("This document has no pages."))?;
        let target = match page {
            "first" => (large.start > 0).then_some(Segment::At(0)),
            "previous" => (large.start > 0).then_some(Segment::Previous),
            "next" => (large.end < large.total).then_some(Segment::Next),
            "last" => (large.end < large.total).then(|| Segment::At(large.total.saturating_sub(1))),
            _ => {
                return Err(Failure::usage("Use --page first, previous, next or last.").into());
            }
        };
        let target = target.ok_or_else(|| failed("There is no such page."))?;
        self.request_segment(Target::Page(target), cx);
        Ok(())
    }

    pub(crate) fn set_encoding(
        &mut self,
        focus: &FocusHandle,
        name: &str,
        convert: bool,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let mut encodings = Encoding::ALL.iter().copied();
        let encoding = encodings
            .find(|encoding| encoding.label().eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                let names: Vec<_> = Encoding::ALL.iter().map(|e| e.label()).collect();
                Failure::usage(format!("Use one of these: {}.", names.join(", ")))
            })?;
        self.code_of(focus, cx)?;
        let edit = self.edit_of(focus).ok_or_else(unloaded)?;
        ensure!(
            edit.document.original.borrow().page.is_none(),
            failed("The encoding of a large file is fixed.")
        );
        if convert {
            ensure!(
                !edit.document.saving.get(),
                failed("This document is being saved. Try again later.")
            );
            edit.document.encoding.set(encoding);
            edit.document.rewrite.set(false);
            let document = edit.document.clone();
            document.emit(super::super::shared::Update::Encoding, cx);
            cx.notify();
            return Ok(());
        }
        ensure!(
            encoding == encoding.without_bom(),
            Failure::usage("A file is read without naming its BOM. Use --convert to add one.")
        );
        ensure!(self.is_current(focus) && self.file.is_some(), unloaded());
        ensure!(!edit.protected(cx), unsaved());
        self.reload_document(View::Encoded(encoding), cx);
        cx.notify();
        Ok(())
    }

    pub(crate) fn start_picture(&mut self, cx: &mut Context<Self>) -> Result<()> {
        if self.editing_picture() {
            return Ok(());
        }
        ensure!(!self.current_protected(cx), unsaved());
        let Some(Load::Ready(page)) = &self.page else {
            return Err(unloaded());
        };
        let Some(Inspection::Image(picture)) = page.inspection() else {
            return Err(failed("This document is not a picture."));
        };
        picture.editable().map_err(failed)?;
        self.edit_picture(cx);
        Ok(())
    }

    /// Save as Ctrl+S does. The result shows in `document_saved` and the error.
    pub(crate) fn save_document(
        &mut self,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> Result<bool> {
        let edit = self.edit_of(focus).ok_or_else(unloaded)?;
        ensure!(
            !edit.composing(cx),
            failed("Somebody is writing with an input method. Try again later.")
        );
        if let Some(path) = self.document_path(focus) {
            peers_idle(&path, cx).map_err(failed)?;
        }
        if !edit.protected(cx) {
            return Ok(false);
        }
        let path = self.document_path(focus);
        ensure!(
            path.is_none_or(|path| lasting_folder(&path, cx).is_none()),
            failed(
                "This picture has no lasting place yet. Save it in the editor or use editor save-as."
            )
        );
        if self.is_current(focus) {
            self.keep_document(cx);
        }
        self.save_buffer(focus, cx);
        Ok(true)
    }

    pub(crate) fn save_error(&self, focus: &FocusHandle) -> Option<String> {
        self.edit_of(focus)?.error.clone()
    }

    /// Write a new file for a document without a name or an edited picture.
    pub(crate) fn save_document_as(
        &mut self,
        focus: &FocusHandle,
        path: &Path,
        cx: &mut Context<Self>,
    ) -> Result<async_channel::Receiver<Result<(), String>>> {
        let edit = self.edit_of(focus).ok_or_else(unloaded)?;
        ensure!(
            !edit.composing(cx),
            failed("Somebody is writing with an input method. Try again later.")
        );
        ensure!(
            !edit.document.saving.get(),
            failed("This document is being saved. Try again later.")
        );
        ensure!(!edit.unapplied(cx), failed(super::super::apply_first()));
        ensure!(
            edit.is_picture() || edit.document.original.borrow().is_new(),
            failed(
                "Only a document without a name or an edited picture is saved under a new name."
            )
        );
        let input = path
            .to_str()
            .ok_or_else(|| Failure::usage("Use a UTF-8 path."))?;
        let (tx, rx) = async_channel::bounded(1);
        self.create_file(focus, Path::new("/"), input, Waiting::Command(tx), cx)
            .map_err(failed)?;
        Ok(rx)
    }

    pub(crate) fn revert_document(
        &mut self,
        focus: &FocusHandle,
        discard: bool,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if let Some(edit) = self.edit_of(focus) {
            ensure!(
                !edit.document.saving.get(),
                failed("This document is being saved. Try again later.")
            );
            ensure!(
                discard
                    || !edit.dirty(cx)
                        && self
                            .document_path(focus)
                            .is_none_or(|path| peers_idle(&path, cx).is_ok()),
                failed("This document has unsaved edits. Add --discard to lose them.")
            );
            let document = edit.document.clone();
            document.emit(super::super::shared::Update::Reload(View::Code), cx);
        } else if self.is_current(focus) {
            self.reload_document(View::Code, cx);
        } else {
            self.invalidate_parked(focus);
        }
        cx.notify();
        Ok(())
    }

    /// Close a document without edits. The keyboard stays in this Editor.
    pub(crate) fn remove_document(
        &mut self,
        focus: &FocusHandle,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        ensure!(
            !self.document_protected(focus, cx),
            failed(
                "This document has unsaved edits. Use editor save, or editor revert --discard, first."
            )
        );
        if let Some(i) = self.document_index(focus) {
            self.close_parked(i, cx);
            return Ok(());
        }
        ensure!(
            self.is_current(focus),
            Failure::missing("The document was closed.")
        );
        let focused = focus.is_focused(w);
        self.close_document(cx);
        if focused {
            w.focus(&self.editor_focus, cx);
        }
        Ok(())
    }

    pub(crate) fn reopen(&mut self, cx: &mut Context<Self>) -> Result<FocusHandle> {
        ensure!(
            self.reopen_document(cx),
            failed("No document was closed in this Editor.")
        );
        Ok(self.editor_focus.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_count_from_one() {
        assert_eq!(parse_place("12").unwrap(), (12, None));
        assert_eq!(parse_place("12:4").unwrap(), (12, Some(4)));
        for wrong in ["", "0", "1:0", "a", "1:", "1:2:3", "-1"] {
            assert!(parse_place(wrong).is_err(), "{wrong}");
        }
    }
}
