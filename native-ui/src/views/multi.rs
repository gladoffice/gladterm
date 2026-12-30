//! Multi-selection follows displayed tree order. Only explicit commands expand
//! a selection into operations, so changing a selection never opens its files.
use super::{Entry, Mode, Open, UiColors, Views, msg, status_bar, tip, tr};
use crate::platform::process::{self, CancelOnDrop};
use gpui::{Context, Div, Task, div, prelude::*};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

pub(crate) type Batch = Arc<[Entry]>;

#[derive(Default)]
pub(super) struct Selection {
    anchor: Option<PathBuf>,
    paths: HashSet<PathBuf>,
    rows: Batch,
    summary: Option<Summary>,
    _load: Option<(Task<()>, CancelOnDrop)>,
}

/// Only apply a delayed action while the same entries are selected in the same folder.
pub(super) struct Choice {
    root: PathBuf,
    focus: Option<PathBuf>,
    rows: Batch,
}

impl Choice {
    pub fn matches(
        &self,
        root: &std::path::Path,
        focus: Option<&std::path::Path>,
        multi: &Selection,
    ) -> bool {
        self.root == root && self.focus.as_deref() == focus && self.rows == multi.rows
    }
}

impl Selection {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn contains(&self, item: &Entry) -> bool {
        self.paths.contains(&item.path)
    }

    pub fn batch(&self, item: &Entry) -> Batch {
        if self.contains(item) {
            self.rows.clone()
        } else {
            Arc::from([item.clone()])
        }
    }

    pub fn active(&self) -> bool {
        !self.rows.is_empty()
    }

    pub fn footer(&self, ui: UiColors, cx: &gpui::App) -> gpui::Stateful<Div> {
        let mut label = msg("{} selected", &[&self.rows.len()]);
        let mut size = None;
        if let Some(summary) = &self.summary {
            if cfg!(unix) {
                label.push_str("   ");
                label.push_str(
                    summary
                        .permissions
                        .as_deref()
                        .unwrap_or_else(|| tr("Mixed")),
                );
            }
            size.clone_from(&summary.size);
        }
        status_bar(ui, cx)
            .id("file-details")
            .justify_between()
            .tooltip(tip(label.clone()))
            .child(div().truncate().child(label))
            .children(size.map(|size| div().flex_none().child(size)))
    }
}

// Directory contents are deliberately excluded. Only add the sizes of files
// explicitly selected, even when their parent is also selected.
struct Summary {
    permissions: Option<String>,
    size: Option<String>,
}

fn summary(rows: &[Entry]) -> Option<Summary> {
    let mut total = rows.first()?.fetch_details()?;
    let mut mixed = false;
    for entry in &rows[1..] {
        if process::load_canceled() {
            return None;
        }
        let info = entry.fetch_details()?;
        mixed |= info.mode != total.mode || info.bytes.is_some() != total.bytes.is_some();
        if let Some(bytes) = info.bytes {
            total.bytes = Some(total.bytes.unwrap_or_default().saturating_add(bytes));
        }
    }
    Some(Summary {
        permissions: (!mixed).then(|| total.permissions()),
        size: total.size(),
    })
}

impl Views {
    pub(super) fn file_choice(&self) -> Choice {
        Choice {
            root: self.root.clone(),
            focus: self.selection.clone(),
            rows: self.multi.rows.clone(),
        }
    }

    pub(super) fn still_selected(&self, choice: &Choice) -> bool {
        choice.matches(&self.root, self.selection.as_deref(), &self.multi)
    }

    pub(super) fn prune_multiselection(&mut self) {
        if !self.multi.active() {
            return;
        }
        let visible = self
            .tree
            .iter()
            .map(|(_, item)| item.as_ref())
            .filter(|item| self.multi.contains(item));
        // Another order keeps the selection. A missing entry ends it.
        let rows: Vec<_> = visible.cloned().collect();
        let old: HashMap<_, _> = self
            .multi
            .rows
            .iter()
            .map(|item| (&item.path, item.inode))
            .collect();
        if rows.len() == old.len()
            && rows
                .iter()
                .all(|item| old.get(&item.path) == Some(&item.inode))
        {
            self.multi.rows = rows.into();
        } else {
            self.multi.clear();
        }
    }

    pub(super) fn refresh_selected_entry(&mut self, updated: &Entry, cx: &mut Context<Self>) {
        if self.multi.contains(updated)
            && let Some(row) = Arc::make_mut(&mut self.multi.rows)
                .iter_mut()
                .find(|row| row.path == updated.path)
        {
            row.clone_from(updated);
            self.refresh_summary(cx);
        }
    }

    pub(super) fn refresh_summary_if_changed(
        &mut self,
        changed: &HashSet<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if !self.multi.paths.is_disjoint(changed) {
            self.refresh_summary(cx);
        }
    }

    fn refresh_summary(&mut self, cx: &mut Context<Self>) {
        let rows = self.multi.rows.clone();
        let cancel = CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move { process::cancelable(flag, || summary(&rows)) });
        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.multi.summary = result;
                cx.notify();
            });
        });
        self.multi._load = Some((task, cancel));
    }

    pub(super) fn set_selection(
        &mut self,
        rows: Vec<Entry>,
        focus: PathBuf,
        anchor: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.selection = rows
            .iter()
            .find(|item| item.path == focus)
            .or_else(|| rows.last())
            .map(|item| item.path.clone());
        self.multi.clear();
        self.multi.anchor = anchor;
        if rows.len() > 1 {
            self.multi.paths = rows.iter().map(|item| item.path.clone()).collect();
            self.multi.rows = rows.into();
            self.refresh_summary(cx);
        }
        cx.notify();
    }

    pub(super) fn select_all_rows(&mut self, cx: &mut Context<Self>) {
        // A folder that only leads to a match also holds names that the filter
        // hides. Selecting it here would delete or move those as well.
        let rows: Vec<_> = self
            .tree
            .iter()
            .filter(|(_, item)| self.matches_filter(item))
            .map(|(_, item)| item.as_ref().clone())
            .collect();
        let Some(first) = rows.first().map(|item| item.path.clone()) else {
            return;
        };
        self.set_selection(rows, first, None, cx);
    }

    /// Where a range ends for a key that leads from one row to `index`. It
    /// passes folders that only lead to a match, or it could never leave them.
    pub(super) fn range_end(&self, index: usize, from: Option<usize>) -> usize {
        let matches = |i: &usize| self.matches_filter(&self.tree[*i].1);
        let after = || (index..self.tree.len()).find(matches);
        let before = || (0..=index).rev().find(matches);
        let end = if from.is_some_and(|from| index < from) {
            before().or_else(after)
        } else {
            after().or_else(before)
        };
        end.unwrap_or(index)
    }

    pub(super) fn extend_selection(
        &mut self,
        index: usize,
        range: bool,
        toggle: bool,
        cx: &mut Context<Self>,
    ) {
        let path = self.tree[index].1.path.clone();
        let anchor = self.multi.anchor.as_ref().or(self.selection.as_ref());
        let start = if range {
            self.tree
                .iter()
                .position(|(_, item)| Some(&item.path) == anchor)
                .unwrap_or(index)
        } else {
            index
        };
        let span = start.min(index)..=start.max(index);
        let rows = self
            .tree
            .iter()
            .enumerate()
            .filter(|(i, (_, item))| {
                let selected =
                    self.multi.contains(item) || self.selection.as_ref() == Some(&item.path);
                if range {
                    // As in select_all_rows. Only a click on a single folder
                    // that leads to a match chooses it.
                    span.contains(i) && (start == index || self.matches_filter(item))
                        || (toggle && selected)
                } else {
                    selected != (*i == index)
                }
            })
            .map(|(_, (_, item))| item.as_ref().clone())
            .collect();
        let anchor = range.then(|| self.tree[start].1.path.clone());
        self.set_selection(rows, path, anchor, cx);
    }

    pub(super) fn click_entry(
        &mut self,
        item: &Entry,
        event: &gpui::ClickEvent,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.modifiers();
        let toggle = modifiers.secondary(cx);
        if toggle || modifiers.shift {
            if let Some(index) = self.tree.iter().position(|(_, row)| row.path == item.path) {
                self.extend_selection(index, modifiers.shift, toggle, cx);
            }
        } else {
            self.multi.clear();
            let twice = event.click_count() == 2;
            if item.is_dir && self.look.mode == Mode::Icons {
                self.selection = Some(item.path.clone());
                cx.notify();
                if twice {
                    self.navigate(item.path.clone(), cx);
                }
            } else if item.link {
                let how = if twice { Open::Keep } else { Open::Preview };
                self.open_link(item.path.clone(), how, cx);
            } else if !item.is_dir && twice {
                self.request_file(item.path.clone(), Open::Keep, None, cx);
            } else {
                self.choose(item.clone(), cx);
            }
        }
    }
}

// Visible descendants are contiguous and always follow their parent.
pub(super) fn roots(entries: &[Entry]) -> Vec<Entry> {
    let mut roots: Vec<Entry> = Vec::new();
    for entry in entries {
        if roots
            .last()
            .is_some_and(|parent| parent.is_dir && entry.path.starts_with(&parent.path))
        {
            continue;
        }
        roots.push(entry.clone());
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::files::{Inspect, MetadataExt};
    use std::fs;

    #[test]
    fn a_late_link_target_only_opens_for_the_original_selection() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("project");
        fs::create_dir(&root).unwrap();
        let target = home.path().join("outside");
        fs::write(&target, "outside").unwrap();
        let link = root.join("link");
        crate::platform::files::symlink(&target, &link).unwrap();
        let mut selection = Selection::default();
        let request = Choice {
            root: root.clone(),
            focus: Some(link.clone()),
            rows: selection.rows.clone(),
        };
        let open =
            |folder: &std::path::Path, focus: Option<&std::path::Path>, multi: &Selection| {
                request
                    .matches(folder, focus, multi)
                    .then(|| fs::canonicalize(&link).unwrap())
            };
        assert_eq!(
            open(&root, Some(&link), &selection),
            Some(fs::canonicalize(target).unwrap())
        );
        assert_eq!(open(&root, Some(&root.join("other")), &selection), None);
        assert_eq!(open(home.path(), Some(&link), &selection), None);
        selection.rows = Arc::from([Entry::read(&link).unwrap(), Entry::read(&root).unwrap()]);
        assert_eq!(open(&root, Some(&link), &selection), None);
    }

    #[test]
    fn summary_only_counts_files_selected_explicitly() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("large"), [0; 4096]).unwrap();
        let file = home.path().join("picked");
        fs::write(&file, "example").unwrap();
        let rows = [folder, file].map(|path| {
            let metadata = path.info().unwrap();
            Entry {
                inode: metadata.ino(),
                path,
                is_dir: metadata.is_dir(),
                link: false,
                details: None,
            }
        });
        let both = summary(&rows).unwrap();
        assert_eq!(both.size.as_deref(), Some("7 B"));
        assert!(both.permissions.is_none());
        let only_folder = summary(&rows[..1]).unwrap();
        assert!(only_folder.size.is_none());
        assert!(only_folder.permissions.unwrap().starts_with('d'));
    }
}
