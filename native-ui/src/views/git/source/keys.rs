//! The keyboard in the lists of Git. A key does what a click on the selected row
//! does, with the same questions and refusals.
use super::super::cursor::{Place, step};
use super::*;
use crate::{
    context_menu::matches_shortcut, platform::input::types_character, views::explorer::page_lines,
};
use gpui::{KeyDownEvent, Modifiers};
use std::cmp::Ordering;

/// Return to the list, as in Files.
const BACK: &str = "Alt+Left";

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Commits,
    /// The message and the files of a commit.
    Files,
    /// The message and the lines of a patch.
    Patch,
    Status,
    Branches,
    Blame,
}

/// Commits have no order that tells where a missing one was.
fn same(equal: bool) -> Ordering {
    if equal {
        Ordering::Equal
    } else {
        Ordering::Greater
    }
}

impl Views {
    /// The list that the view shows. None while it loads or shows an error.
    fn git_list(&self) -> Option<List> {
        let panel = &self.git_panel;
        if let Some(blame) = &panel.blame {
            return matches!(blame.data, Load::Ready(_)).then_some(List::Blame);
        }
        if let Some(source) = &panel.source {
            if let Some(branches) = &source.branches {
                return matches!(branches, Load::Ready(_)).then_some(List::Branches);
            }
            if source.patch.is_none() {
                return source.repo.is_some().then_some(List::Status);
            }
        }
        let doc = &self.git_page()?.doc;
        if doc.history.is_some() {
            return Some(List::Commits);
        }
        doc.patch.as_ref()?;
        Some(if panel.lists_files(doc) {
            List::Files
        } else {
            List::Patch
        })
    }

    fn git_page(&self) -> Option<&Preview> {
        match &self.page {
            Some(Load::Ready(Page::Preview(page))) => Some(page),
            _ => None,
        }
    }

    fn git_page_mut(&mut self) -> Option<&mut Preview> {
        match &mut self.page {
            Some(Load::Ready(Page::Preview(page))) => Some(page),
            _ => None,
        }
    }

    fn git_blame(&self) -> Option<(&Attribution, &Blame)> {
        let blame = self.git_panel.blame.as_deref()?;
        match &blame.data {
            Load::Ready(data) => Some((blame, data)),
            _ => None,
        }
    }

    fn git_branches(&self) -> Option<(&Source, &[Branch])> {
        let source = self.git_panel.source.as_deref()?;
        match &source.branches {
            Some(Load::Ready(branches)) => Some((source, branches)),
            _ => None,
        }
    }

    /// Where the selection is, and the number of rows.
    fn git_place(&self, list: List) -> Option<(Option<Place>, usize)> {
        Some(match list {
            List::Commits => {
                let rows = &self.git_page()?.doc.rows;
                let selected = &self.git_panel.selected;
                let order = |i: usize, id: &String| same(rows[i].commit.as_ref() == Some(id));
                (selected.place(rows.len(), order), rows.len())
            }
            List::Blame => {
                let (blame, data) = self.git_blame()?;
                let count = data.lines.len();
                let place = blame.selected.place(count, |i, (line, id)| {
                    i.cmp(line).then_with(|| same(data.lines[i].0 == *id))
                });
                (place, count)
            }
            List::Branches => {
                let (source, branches) = self.git_branches()?;
                let order = |i: usize, name: &String| branches[i].name.cmp(name);
                (source.branch.place(branches.len(), order), branches.len())
            }
            List::Status => {
                let source = self.git_panel.source.as_ref()?;
                let items = &source.repo.as_ref()?.items;
                (source.place(items), items.len())
            }
            List::Files => {
                let page = self.git_page()?;
                let patch = page.doc.patch.as_ref()?;
                // The rows of a loaded patch stay the same.
                let place = page.file.get().map(|row| Place::At(*row));
                (place, patch.message.len() + patch.files.len())
            }
            List::Patch => {
                let page = self.git_page()?;
                let patch = page.doc.patch.as_ref()?;
                let details = patch.message.len();
                let split = self.git_panel.split;
                let place = page.line.get().map(|&row| {
                    Place::At(match row.checked_sub(details) {
                        Some(line) if split => details + patch.split_index(line),
                        _ => row,
                    })
                });
                let lines = if split {
                    patch.split.len()
                } else {
                    page.doc.rows.len()
                };
                (place, details + lines)
            }
        })
    }

    /// Rows that fit into the list, less one.
    fn git_page_step(&self, list: List, count: usize) -> usize {
        let scroll = match list {
            List::Commits => self.git_page().map(|page| &page.scroll),
            List::Patch => {
                let page = self.git_page();
                let details = page.and_then(|page| page.doc.patch.as_ref());
                let lines = count - details.map_or(0, |patch| patch.message.len());
                return page.map_or(1, |page| page_lines(&page.scroll, lines));
            }
            List::Status => {
                let source = self.git_panel.source.as_ref();
                return source.map_or(1, |source| page_lines(&source.scroll, source.rows.len()));
            }
            List::Branches => self.git_panel.source.as_ref().map(|source| &source.scroll),
            List::Blame => self.git_panel.blame.as_ref().map(|blame| &blame.scroll),
            List::Files => {
                let Some(page) = self.git_page() else {
                    return 1;
                };
                let height = page.list.bounds().size.height;
                let all = height + page.list.max_offset().y;
                let visible = height * count as f32 / all.max(px(1.));
                return (visible as usize).saturating_sub(1).max(1);
            }
        };
        scroll.map_or(1, |scroll| page_lines(scroll, count))
    }

    /// Select a row and scroll it into view.
    fn select_git_row(&mut self, list: List, index: usize) -> Option<()> {
        let near = ScrollStrategy::Nearest;
        match list {
            List::Commits => {
                let page = self.git_page()?;
                let id = page.doc.rows.get(index)?.commit.clone()?;
                page.scroll.scroll_to_item(index, near);
                self.git_panel.selected.set(id);
            }
            List::Blame => {
                let id = self.git_blame()?.1.lines.get(index)?.0.clone();
                let blame = self.git_panel.blame.as_mut()?;
                blame.scroll.scroll_to_item(index, near);
                blame.selected.set((index, id));
            }
            List::Branches => {
                let name = self.git_branches()?.1.get(index)?.name.clone();
                let source = self.git_panel.source.as_mut()?;
                source.scroll.scroll_to_item(index, near);
                source.branch.set(name);
            }
            List::Status => {
                let source = self.git_panel.source.as_mut()?;
                source.select(index);
                // The heading above the first file belongs to it.
                let row = source
                    .rows
                    .iter()
                    .position(|row| matches!(row, Line::File(i) if *i == index));
                let row = row.filter(|_| index > 0).unwrap_or(0);
                source.scroll.scroll_to_item(row, near);
            }
            List::Files => {
                let page = self.git_page_mut()?;
                page.file.set(index);
                page.list.scroll_to_item(index);
            }
            List::Patch => {
                let split = self.git_panel.split;
                let page = self.git_page_mut()?;
                let patch = page.doc.patch.as_ref()?;
                let details = patch.message.len();
                let Some(row) = index.checked_sub(details) else {
                    page.line.set(index);
                    page.details.scroll_to_item(index);
                    return Some(());
                };
                page.scroll.scroll_to_item(row, near);
                let line = if split {
                    patch.split.get(row)?.first()
                } else {
                    row
                };
                page.line.set(details + line);
            }
        }
        Some(())
    }

    /// Go to the next or the previous hunk of a patch.
    fn step_hunk(&mut self, back: bool) -> Option<()> {
        let page = self.git_page()?;
        let patch = page.doc.patch.as_ref()?;
        let details = patch.message.len();
        let line = page.line.get().and_then(|row| row.checked_sub(details));
        let mut rows = page.doc.rows.iter();
        let hunk = |row: &Row| row.text.starts_with("@@ ");
        let next = match (back, line) {
            (true, line) => rows.take(line?).rposition(hunk)?,
            (false, None) => rows.position(hunk)?,
            (false, Some(line)) => line + 1 + rows.skip(line + 1).position(hunk)?,
        };
        let index = if self.git_panel.split {
            patch.split_index(next)
        } else {
            next
        };
        self.select_git_row(List::Patch, details + index)
    }

    /// Do what a click on the row does.
    fn open_git_row(&mut self, list: List, index: usize, w: &Window, cx: &mut Context<Self>) {
        match list {
            List::Commits => {
                let rows = self.git_page().map(|page| &page.doc.rows);
                if let Some(id) = rows.and_then(|rows| rows.get(index)?.commit.clone()) {
                    self.open_commit(id, cx);
                }
            }
            List::Blame => {
                let line = self.git_blame().and_then(|(_, data)| data.lines.get(index));
                if let Some((id, _)) = line.cloned() {
                    self.change_git_view(Mode::Commit(id), cx);
                }
            }
            List::Branches => {
                let branch = self.git_branches().and_then(|(_, all)| all.get(index));
                if let Some(branch) = branch.cloned() {
                    self.choose_branch(branch, w, cx);
                }
            }
            List::Status => {
                let source = self.git_panel.source.as_ref();
                let repo = source.and_then(|source| source.repo.as_ref());
                if repo.is_some_and(|repo| opens(&repo.items[index])) {
                    self.source_patch(index, true, cx);
                }
            }
            List::Files | List::Patch => {
                let Some(patch) = self.git_page().and_then(|page| page.doc.patch.as_ref()) else {
                    return;
                };
                if let Some(row) = index.checked_sub(patch.message.len()) {
                    if list == List::Files {
                        self.open_change(row, cx);
                    } else if let Some(&line) = self.git_page().and_then(|page| page.line.get()) {
                        self.copy_line(line - patch.message.len(), cx);
                    }
                } else if let Some(value) = detail_value(&patch.message, index) {
                    cx.write_to_clipboard(ClipboardItem::new_string(value));
                }
            }
        }
    }

    /// Stage or unstage what is selected.
    fn stage_selected(&mut self, list: List, index: usize, cx: &mut Context<Self>) {
        if list == List::Patch {
            let page = self.git_page().filter(|_| self.git_panel.source.is_some());
            let hunk = page.and_then(|page| self.current_hunk(page));
            if let Some(row) = hunk {
                self.toggle_hunk(row, cx);
            }
        } else if list == List::Status
            && self.git_panel.loading.is_none()
            && let Some(repo) = self.listed()
            && !repo.conflicts()
            && !repo.items[index].blocked
        {
            self.toggle_file(index, cx);
        }
    }

    fn listed(&self) -> Option<&Repo> {
        self.git_panel.listed()
    }

    /// Return to the list above, like the Back and History buttons.
    fn leave_git_page(&mut self, cx: &mut Context<Self>) {
        if self.git_panel.files {
            self.git_panel.files = false;
            cx.notify();
        } else if let Some(source) = &self.git_panel.source {
            if source.patch.is_some() || source.branches.is_some() {
                self.open_source(cx);
            }
        } else if self.git_panel.blame.is_none() && self.git != Mode::History {
            self.change_git_view(Mode::History, cx);
        }
    }

    /// A key in Git. Returns false if it means nothing here. The keys of a field
    /// stay with it, except for Tab, which it does not use.
    pub(crate) fn git_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(focus) = self.pane_focus.clone() else {
            return false;
        };
        let key = e.keystroke.key.as_str();
        let plain = e.keystroke.modifiers == Modifiers::default();
        if types_character(e, cx) {
            return false;
        }
        if !focus.is_focused(w) {
            let leaves =
                plain && key == "tab" && self.message_focused(w, cx) && !self.message_composing(cx);
            if leaves {
                w.focus(&focus, cx);
            }
            return leaves;
        }
        if matches_shortcut(e, BACK) {
            if !e.is_held {
                self.leave_git_page(cx);
            }
            return true;
        }
        let Some(list) = self.git_list() else {
            return false;
        };
        let Some((place, count)) = self.git_place(list) else {
            return false;
        };
        let row = match place {
            Some(Place::At(row)) if row < count => Some(row),
            _ => None,
        };
        if list == List::Files && matches_shortcut(e, Related::SHORTCUT) {
            if !e.is_held
                && let Some(row) = row
                && let Some(patch) = self.git_page().and_then(|page| page.doc.patch.as_ref())
                && let Some(file) = row.checked_sub(patch.message.len())
                && let Some(path) = &patch.files[file].path_in_project
            {
                cx.emit(Related(path.clone()));
            }
            return true;
        }
        if !plain {
            return false;
        }
        if let Some(row) = step(key, place, count, || self.git_page_step(list, count)) {
            self.select_git_row(list, row);
            cx.notify();
            return true;
        }
        match key {
            "left" | "right" if list == List::Patch => {
                self.step_hunk(key == "left");
                cx.notify();
            }
            "enter" | "space" => {
                if !e.is_held
                    && let Some(row) = row
                {
                    if key == "enter" {
                        self.open_git_row(list, row, w, cx);
                    } else {
                        self.stage_selected(list, row, cx);
                    }
                }
            }
            "tab" if list == List::Status => {
                if let Some(draft) = &self.git_panel.draft {
                    w.focus(&draft.read(cx).focus.clone(), cx);
                }
            }
            "f" if matches!(list, List::Patch | List::Files) => {
                let shows_patch = |page: &Preview| !page.doc.rows.is_empty();
                if !e.is_held && self.git_page().is_some_and(shows_patch) {
                    self.toggle_files(cx);
                    // The keyboard starts at the first file, below the message.
                    if let Some(page) = self.git_page_mut()
                        && page.file.get().is_none()
                        && let Some(patch) = &page.doc.patch
                        && !patch.files.is_empty()
                    {
                        page.file.set(patch.message.len());
                    }
                }
            }
            _ => return false,
        }
        true
    }
}
