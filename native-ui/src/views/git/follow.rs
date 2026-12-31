//! Git follows its repository without Refresh. The system reports changes in
//! `.git`, and Files reports those in its folders. Whatever somebody reads further
//! down or has open stays in place.
use super::{
    super::follow::{Follower, LONG_PAUSE, PAUSE, Step, project},
    *,
};
use crate::platform::files::watch::Changes;
use data::git::status;
use std::collections::HashSet;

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
/// commits, because it grows while somebody scrolls.
fn same(shown: &Document, new: &Document) -> bool {
    let mut rows = shown.rows.iter().zip(&new.rows);
    let count = shown.rows.len();
    (count == new.rows.len() || shown.history.is_some() && count > new.rows.len())
        && rows.all(|(a, b)| a.text == b.text && a.commit == b.commit && a.metadata == b.metadata)
        && match (&shown.history, &new.history) {
            (Some(a), Some(b)) => {
                let mut nodes = a.graph.iter().zip(&b.graph);
                nodes.all(|(a, b)| a.refs == b.refs)
            }
            _ => true,
        }
}

impl Views {
    pub(in crate::views) fn follow_repository(&mut self, cx: &mut Context<Self>) {
        let place = self.visible.then(|| (self.root.clone(), PathBuf::new()));
        let follower = &mut self.git_panel.follower;
        Follower::set(follower, place, folders, Self::check_repository, cx);
    }

    /// Load what the pane shows once more and exchange it only if it differs.
    fn check_repository(&mut self, changes: &Changes, first: bool, cx: &mut Context<Self>) -> Step {
        // Only the folder of the worktree itself changed, or Files told.
        let mut changed = changes.metadata.iter().filter_map(|path| path.parent());
        let outside = changed.all(|dir| dir == self.root)
            && changes.directories.iter().all(|dir| *dir == self.root);
        let panel = &mut self.git_panel;
        // Blame shows HEAD at the time it was asked for.
        if panel.blame.is_some() {
            return Step::Done;
        }
        let loading = panel.loading.is_some() || matches!(self.page, Some(Load::Pending { .. }));
        // What a pane loads as it comes back is new enough.
        if first && (loading || panel.source.is_none()) {
            return Step::Done;
        }
        if loading {
            return Step::Later;
        }
        if panel.source.is_some() {
            return self.check_source(outside, cx);
        }
        if outside && self.git != Mode::Worktree {
            return Step::Done;
        }
        // Return to a new list, unless that would lose the place in it.
        panel.back.take_if(|page| at_top(page));
        if matches!(self.git, Mode::Commit(_) | Mode::Compare(..)) {
            return Step::Done;
        }
        match &self.page {
            Some(Load::Message(_)) if !outside => {
                self.refresh(cx);
                return Step::Done;
            }
            Some(Load::Ready(Page::Preview(page))) if at_top(page) => {}
            _ => return Step::Done,
        }
        let shown = self.shown_page();
        let (root, file, mode) = shown.clone();
        let cancel = process::CancelOnDrop::default();
        let flag = cancel.flag();
        let job = cx.background_spawn(async move {
            process::cancelable(flag, || {
                let doc = data::load_view(&root, file.as_deref(), mode.view())?;
                let widest = widest_row(&doc.rows);
                Ok::<_, String>((doc, widest))
            })
        });
        let check = cx.spawn(async move |this, cx| {
            let _cancel = cancel;
            let Ok((doc, widest)) = job.await else {
                return;
            };
            let _ = this.update(cx, |v, cx| {
                if v.shown_page() != shown
                    || v.git_panel.source_open()
                    || v.git_panel.loading.is_some()
                {
                    return;
                }
                if let Some(Load::Ready(Page::Preview(page))) = &mut v.page
                    && at_top(page)
                    && !same(&page.doc, &doc)
                {
                    let line = std::mem::take(&mut page.line);
                    **page = Preview::new(doc, widest);
                    let count = page.details_count() + page.doc.rows.len();
                    if line.is(|line| *line < count) {
                        page.line = line;
                    }
                    v.head_from_history();
                    cx.notify();
                }
            });
        });
        Step::Check(check, if outside { LONG_PAUSE } else { PAUSE })
    }

    fn shown_page(&self) -> (PathBuf, Option<PathBuf>, Mode) {
        let file = self.file.clone().filter(|_| self.file_scope);
        (self.root.clone(), file, self.git.clone())
    }
}

#[test]
fn a_longer_history_with_the_same_start_did_not_change() {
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
    assert!(same(&shown, &history(&[("b", "HEAD"), ("a", "")])));
    assert!(same(&shown, &history(&[("b", "HEAD")])));
    assert!(!same(&shown, &history(&[("b", ""), ("a", "HEAD")])));
    assert!(!same(
        &shown,
        &history(&[("c", ""), ("b", "HEAD"), ("a", "")])
    ));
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
