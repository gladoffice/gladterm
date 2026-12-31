//! Git follows its repository without Refresh. The system reports changes in
//! `.git`, and Files reports those in its folders. Whatever somebody reads further
//! down or has open stays in place.
use super::{
    super::follow::{Follower, LONG_PAUSE, PAUSE, Step, project},
    *,
};
use crate::platform::files::watch::Changes;
use data::git::status;
use std::{collections::HashSet, rc::Rc};

impl Panel {
    /// Something changed outside `.git`.
    pub(in crate::views) fn recheck(&self) {
        if let Some(follower) = &self.follower {
            follower.nudge();
        }
    }
}

fn folders(root: &Path, _: &Path) -> HashSet<PathBuf> {
    let mut folders = project(root);
    if let Some(admin) = status::admin_folder(root) {
        // That of a linked worktree or a submodule is inside another project.
        let git = admin.ancestors().find(|dir| dir.ends_with(".git"));
        folders.extend(git.and_then(Path::parent).map(Path::to_owned));
        folders.insert(admin);
    }
    folders
}

fn at_top(page: &Preview) -> bool {
    let patch = page.scroll.0.borrow().base_handle.offset().y;
    patch >= px(0.) && page.list.offset().y >= px(0.)
}

/// Whether a list or patch would look the same. The shown history can have more
/// commits than one page, because it grows while somebody scrolls.
fn same(shown: &Document, new: &Document) -> bool {
    let (old, page) = (shown.history.as_deref(), new.history.as_deref());
    let more = page.is_some_and(|page| page.next.is_some());
    (more || shown.rows.len() == new.rows.len())
        && shown.rows.starts_with(&new.rows)
        && old
            .zip(page)
            .is_none_or(|(old, page)| old.graph.starts_with(&page.graph))
}

/// The same file in the new patch. Names that look the same can differ, so only
/// the exact path counts. A name that is not UTF-8 has none.
fn find_file(old: &Document, new: &Document, index: usize) -> Option<usize> {
    let old = old.patch.as_ref()?.files.get(index)?;
    let path = old.path_in_project.as_ref()?;
    let mut files = new.patch.as_ref()?.files.iter();
    files.position(|file| file.path_in_project.as_ref() == Some(path))
}

/// The same line in the new patch, if that of its file did not change.
fn find_line(old: &Document, new: &Document, line: usize) -> Option<usize> {
    fn rows(doc: &Document, index: usize) -> Option<(usize, &[Row])> {
        let files = &doc.patch.as_ref()?.files;
        let start = files.get(index)?.row;
        let end = files.get(index + 1).map_or(doc.rows.len(), |file| file.row);
        Some((start, &doc.rows[start..end]))
    }
    let files = &old.patch.as_ref()?.files;
    let index = files.iter().rposition(|file| file.row <= line)?;
    let (from, before) = rows(old, index)?;
    let (to, after) = rows(new, find_file(old, new, index)?)?;
    (before == after).then_some(to + line - from)
}

impl Views {
    pub(in crate::views) fn follow_repository(&mut self, cx: &mut Context<Self>) {
        let place = self.visible.then(|| (self.root.clone(), PathBuf::new()));
        let follower = &mut self.git_panel.follower;
        Follower::set(follower, place, folders, Self::check_repository, cx);
    }

    /// Read the branch, and what the pane shows from its first row. Exchange only
    /// what differs. A patch of commits and Blame stay as they are.
    fn check_repository(&mut self, changes: &Changes, cx: &mut Context<Self>) -> Step {
        // Only the folder of the worktree itself changed, or Files told.
        let mut changed = changes.metadata.iter().filter_map(|path| path.parent());
        let outside = changed.all(|dir| dir == self.root)
            && changes.directories.iter().all(|dir| *dir == self.root);
        let panel = &mut self.git_panel;
        if panel.loading.is_some() || matches!(self.page, Some(Load::Pending { .. })) {
            return Step::Later;
        }
        if panel.source.is_some() {
            return self.check_source(outside, cx);
        }
        if !outside {
            // Return to a new list, unless that would lose the place in it.
            panel.back.take_if(|page| at_top(page));
        }
        // The handle also tells this page from one that a refresh loads meanwhile.
        let shown = match &self.page {
            Some(Load::Ready(Page::Preview(page))) if at_top(page) => Some(page.scroll.clone()),
            _ => None,
        };
        let follows = match self.git {
            Mode::Worktree => true,
            Mode::History => !outside && panel.blame.is_none(),
            Mode::Commit(_) | Mode::Compare(..) => false,
        };
        let failed = !outside && matches!(self.page, Some(Load::Message(_)));
        let load = follows && (shown.is_some() || failed);
        if outside && !load {
            return Step::Done;
        }
        let root = self.root.clone();
        let file = self.file.clone().filter(|_| self.file_scope);
        let view = self.git.view();
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || {
                let doc = load.then(|| data::load_view(&root, file.as_deref(), view));
                let page = doc.and_then(Result::ok).map(|doc| {
                    let widest = widest_row(&doc.rows);
                    (doc, widest)
                });
                (log::branch(&root), root, page)
            })
        });
        let check = cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let (branch, root, page) = job.await;
            let _ = this.update(cx, |v, cx| {
                if v.root != root || v.git_panel.source.is_some() {
                    return;
                }
                v.set_head(branch, cx);
                let Some((doc, widest)) = page.filter(|_| v.git_panel.blame.is_none()) else {
                    return;
                };
                if matches!(v.page, Some(Load::Message(_))) {
                    // Git works again.
                    v.refresh(cx);
                } else if let Some(Load::Ready(Page::Preview(page))) = &mut v.page
                    && shown.is_some_and(|shown| Rc::ptr_eq(&shown.0, &page.scroll.0))
                    && at_top(page)
                    && !same(&page.doc, &doc)
                {
                    let line = page.line.get();
                    let line = line.and_then(|&line| find_line(&page.doc, &doc, line));
                    let file = page.file.get();
                    let file = file.and_then(|&file| find_file(&page.doc, &doc, file));
                    page.line = Cursor::new(line);
                    page.file = Cursor::new(file);
                    page.copied = None;
                    page.widest = widest;
                    page.doc = doc;
                    // Older commits that still load belong to the old list.
                    v.git_panel.loading = None;
                    v.git_panel.failure = None;
                    cx.notify();
                }
            });
        });
        Step::Check(check, if outside { LONG_PAUSE } else { PAUSE })
    }
}

#[test]
fn only_a_history_with_more_pages_can_be_longer_than_its_first_one() {
    let history = |commits: &[(&str, &str)]| Document {
        history: Some(Box::new(History {
            graph: commits
                .iter()
                .map(|(_, refs)| Node {
                    lane: 0,
                    incoming: 0,
                    parents: 0,
                    refs: (*refs).into(),
                })
                .collect(),
            ..Default::default()
        })),
        rows: commits
            .iter()
            .map(|(id, _)| Row {
                commit: Some((*id).into()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let shown = history(&[("b", "HEAD"), ("a", "")]);
    let mut page = history(&[("b", "HEAD")]);
    // Another program removed the older commit.
    assert!(!same(&shown, &page));
    assert!(!same(&shown, &history(&[])));
    page.history.as_mut().unwrap().next = Some(Default::default());
    assert!(same(&shown, &page));
    assert!(same(&shown, &history(&[("b", "HEAD"), ("a", "")])));
    assert!(!same(&shown, &history(&[("b", ""), ("a", "HEAD")])));
    assert!(!same(
        &shown,
        &history(&[("c", ""), ("b", "HEAD"), ("a", "")])
    ));
}

#[test]
fn a_selected_line_stays_with_its_file_or_is_gone() {
    // One list of lines for each file.
    let patch = |files: &[(&str, &[&str])]| {
        let mut doc = Document::default();
        let mut patch = Patch::default();
        for (path, lines) in files {
            patch.files.push(log::Change {
                status: 'M',
                path: (*path).into(),
                previous_path: None,
                path_in_project: Some((*path).into()),
                row: doc.rows.len(),
            });
            doc.rows.extend(lines.iter().map(|line| Row {
                text: (*line).into(),
                ..Default::default()
            }));
        }
        doc.patch = Some(Box::new(patch));
        doc
    };
    let old = patch(&[("b", &["b", "+1"]), ("c", &["c", "+2"])]);
    let new = patch(&[
        ("a", &["a"]),
        ("b", &["b", "+0", "+1"]),
        ("c", &["c", "+2"]),
    ]);
    assert_eq!(find_line(&old, &new, 3), Some(5));
    assert_eq!(find_line(&old, &new, 1), None);
    assert_eq!(find_line(&new, &old, 0), None);
    assert_eq!(find_file(&old, &new, 1), Some(2));
    assert_eq!(find_file(&new, &old, 0), None);
    let mut twins = patch(&[("a    b", &["a"]), ("a    b", &["b"])]);
    let files = &mut twins.patch.as_mut().unwrap().files;
    files[0].path_in_project = Some("a\tb".into());
    assert_eq!(find_file(&twins, &twins, 1), Some(1));
    twins.patch.as_mut().unwrap().files[1].path_in_project = None;
    assert_eq!(find_file(&twins, &twins, 1), None);
}

#[test]
fn a_repository_is_watched_from_the_top_of_its_project() {
    let dir = tempfile::tempdir().unwrap();
    let top = crate::platform::files::canonicalize(dir.path()).unwrap();
    let [main, linked, moved] = ["main", "linked", "moved"].map(|name| top.join(name));
    let admin = main.join(".git/worktrees/linked");
    for dir in [&admin, &linked, &moved] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let watched = |root: &Path| folders(root, Path::new(""));
    let set = |paths: &[&Path]| -> HashSet<PathBuf> {
        paths.iter().map(|&path| path.to_owned()).collect()
    };
    assert_eq!(watched(&main), set(&[&main, &main.join(".git")]));
    // Without a repository, the folder tells when it gets one.
    assert_eq!(watched(&linked), set(&[&linked]));
    let link = format!("gitdir: {}\n", admin.display());
    std::fs::write(linked.join(".git"), link).unwrap();
    assert_eq!(watched(&linked), set(&[&linked, &main, &admin]));
    let missing = main.join("gone");
    assert_eq!(
        watched(&missing),
        set(&[&missing, &main, &main.join(".git")])
    );
    let link = "gitdir: ../main/.git/worktrees/linked\n";
    std::fs::write(linked.join(".git"), link).unwrap();
    assert_eq!(watched(&linked), set(&[&linked, &main, &admin]));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(main.join(".git"), moved.join(".git")).unwrap();
        assert_eq!(watched(&moved), set(&[&moved, &main, &main.join(".git")]));
    }
}
