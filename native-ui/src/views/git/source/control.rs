//! What commands need from a Git view. They use the same calls as its buttons
//! and never write to the repository.
use super::*;
use crate::views::control::{Place, failed};
use anyhow::{Result, ensure};
use gladterm_control::commands::{
    Failure,
    git::{GitFile, GitView},
};

/// Files that one result lists at most.
const MOST: usize = 5000;

/// What a command wants to see.
#[derive(Clone)]
pub(crate) enum GitTarget {
    /// Whatever the view shows.
    Current,
    History,
    Commit(String),
    Compare(String, String),
    Worktree,
    Status,
    /// The staged or the other changes of one file, after `Status`.
    Patch {
        staged: bool,
    },
    Blame,
}

impl GitTarget {
    /// Look up the versions of a command. Runs in the background.
    pub fn resolve(root: &Path, from: Option<&str>, to: &str) -> Result<Self, Failure> {
        let id = |name| {
            data::git::resolve(root, name)
                .map_err(|e| Failure::missing(format!("{e} See git history.")))
        };
        Ok(match from {
            Some(from) => Self::Compare(id(from)?, id(to)?),
            None => Self::Commit(id(to)?),
        })
    }
}

/// The repository of a folder. Runs in the background.
pub(in crate::views) fn repository(folder: &Path) -> Result<PathBuf, Failure> {
    data::git::source::location(folder)
        .map(|(root, _)| root)
        .map_err(|e| Failure::missing(format!("{} is in no Git repository. {e}", folder.display())))
}

fn group_name(group: Group) -> &'static str {
    match group {
        Group::Conflicts => "conflicts",
        Group::Staged => "staged",
        Group::Changes => "changes",
        Group::Untracked => "untracked",
    }
}

/// Why a page shows nothing, or not all of the history.
fn page_error(page: &Load<Page>) -> Option<&String> {
    match page {
        Load::Message(error) => Some(error).filter(|error| !error.is_empty()),
        Load::Ready(Page::Preview(page)) => page.doc.history.as_ref()?.failure.as_ref(),
        _ => None,
    }
}

#[test]
fn a_failed_page_of_the_history_is_an_error_of_that_page_only() {
    let page = |history| {
        let doc = data::Document {
            history,
            ..Default::default()
        };
        Load::Ready(Page::Preview(Box::new(Preview::new(doc, None))))
    };
    let failed = History {
        failure: Some("late".into()),
        ..Default::default()
    };
    assert_eq!(page_error(&page(Some(failed.into()))).unwrap(), "late");
    assert!(page_error(&page(None)).is_none());
}

impl Views {
    /// Git runs for this view, or a change of the repository is not finished.
    fn git_loading(&self) -> bool {
        let panel = &self.git_panel;
        let blame = panel.blame.as_ref();
        self.nav.pending.is_some()
            || panel.loading.is_some()
            || matches!(self.page, Some(Load::Pending { .. }))
            || blame.is_some_and(|blame| matches!(blame.data, Load::Pending { .. }))
            || panel
                .source
                .as_ref()
                .is_some_and(|source| matches!(source.branches, Some(Load::Pending { .. })))
    }

    pub(crate) fn git_ready(&self) -> bool {
        !self.git_loading()
    }

    /// Why the view shows nothing.
    fn git_error(&self) -> Option<String> {
        let panel = &self.git_panel;
        if let Some(error) = &panel.failure {
            return Some(error.clone());
        }
        if let Some(blame) = &panel.blame {
            return match &blame.data {
                Load::Message(error) => Some(error.clone()),
                _ => None,
            };
        }
        page_error(self.page.as_ref()?).cloned()
    }

    pub(crate) fn check_git(&self) -> Result<()> {
        match self.git_error() {
            Some(error) => Err(failed(error)),
            None => Ok(()),
        }
    }

    pub(crate) fn git_info(&self, place: &Place) -> GitView {
        let (follow, source) = crate::views::control::follow_name(&self.follow);
        let mut info = GitView {
            view: place.view,
            tab: place.tab,
            dock: place.dock.clone(),
            visible: place.visible,
            loading: self.git_loading(),
            folder: self.root.to_string_lossy().into_owned(),
            follow: follow.into(),
            source,
            split: self.git_panel.split,
            list_files: self.git_panel.files,
            notice: self.git_error().or_else(|| self.notice.clone()),
            ..GitView::default()
        };
        let path = |path: &Path| path.to_string_lossy().into_owned();
        let panel = &self.git_panel;
        let mut status = false;
        info.shows = if let Some(blame) = &panel.blame {
            info.file = Some(path(&blame.path));
            "blame"
        } else if let Some(source) = &panel.source {
            let repo = source.repo.as_ref();
            info.branch = repo.map(|repo| repo.branch.clone());
            if let (Some(index), Some(repo)) = (source.patch, repo) {
                info.file = Some(path(&repo.root.join(&repo.items[index].path)));
                "diff"
            } else if source.branches.is_some() {
                "branches"
            } else {
                status = true;
                "status"
            }
        } else {
            let file = self.file.as_deref().filter(|_| self.file_scope);
            info.file = file.map(path);
            match &self.git {
                Mode::History => "history",
                Mode::Worktree => "worktree",
                Mode::Commit(id) => {
                    info.commit = Some(id.clone());
                    "commit"
                }
                Mode::Compare(from, to) => {
                    info.from = Some(from.clone());
                    info.commit = Some(to.clone());
                    "compare"
                }
            }
        }
        .into();
        if status {
            if let Some(repo) = panel
                .source
                .as_ref()
                .and_then(|source| source.repo.as_ref())
            {
                info.truncated = repo.items.len() > MOST;
                let items = repo.items.iter().take(MOST);
                info.files = items
                    .map(|item| GitFile {
                        status: item.status.into(),
                        path: item.path.clone(),
                        previous: None,
                        group: Some(group_name(item.group).into()),
                    })
                    .collect();
            }
        } else if panel.blame.is_none()
            && let Some(Load::Ready(Page::Preview(page))) = &self.page
        {
            info.truncated = page.doc.truncated;
            if let Some(patch) = &page.doc.patch {
                info.truncated |= patch.files.len() > MOST;
                let files = patch.files.iter().take(MOST);
                info.files = files
                    .map(|file| GitFile {
                        status: file.status.into(),
                        path: file.path.clone(),
                        previous: file.previous_path.clone(),
                        group: None,
                    })
                    .collect();
            }
        }
        info
    }

    /// Show something of the repository of this view.
    pub(crate) fn show_git(
        &mut self,
        target: GitTarget,
        file: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if matches!(target, GitTarget::Current) {
            return Ok(());
        }
        ensure!(
            !self.git_loading(),
            failed("Git is still working in this view. Try again later.")
        );
        let mode = match target {
            GitTarget::Current => return Ok(()),
            GitTarget::History => Mode::History,
            GitTarget::Commit(id) => Mode::Commit(id),
            GitTarget::Compare(from, to) => Mode::Compare(from, to),
            GitTarget::Worktree => Mode::Worktree,
            GitTarget::Status => {
                if self.git_panel.source.is_some() {
                    self.refresh_git_source(cx);
                } else {
                    self.open_source(cx);
                }
                return Ok(());
            }
            GitTarget::Patch { staged } => return self.show_patch(staged, file.as_deref(), cx),
            GitTarget::Blame => {
                let file = file.ok_or_else(|| Failure::usage("Name a file."))?;
                self.show_blame(file, cx);
                return Ok(());
            }
        };
        let scope = file.is_some();
        if scope || self.file_scope {
            // As the buttons for the project and the file do.
            self.git_panel.clear();
            self.page = None;
            self.file_scope = scope;
            self.file = file.or(self.file.take());
        }
        if let Mode::Commit(id) = &mode {
            self.git_panel.selected.set(id.clone());
        }
        self.change_git_view(mode, cx);
        Ok(())
    }

    fn show_patch(
        &mut self,
        staged: bool,
        file: Option<&Path>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.check_git()?;
        let source = self.git_panel.source.as_ref();
        let repo = source.and_then(|source| source.repo.clone());
        let repo = repo.ok_or_else(|| failed("The status is not loaded. Try again."))?;
        let file = file.ok_or_else(|| Failure::usage("Name a file."))?;
        let index = repo.items.iter().position(|item| {
            (item.group == Group::Staged) == staged && repo.root.join(&item.path) == file
        });
        let index = index.ok_or_else(|| {
            let what = if staged { "staged" } else { "unstaged" };
            Failure::missing(format!(
                "{} has no {what} changes. See git status.",
                file.display()
            ))
        })?;
        self.source_patch(index, false, cx);
        Ok(())
    }

    pub(crate) fn set_diff(
        &mut self,
        split: Option<bool>,
        list_files: Option<bool>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let patch = matches!(&self.page, Some(Load::Ready(Page::Preview(page)))
            if page.doc.patch.is_some());
        ensure!(
            patch && self.git_panel.blame.is_none(),
            failed("This view shows no diff. Use git diff first.")
        );
        if split.is_some_and(|split| split != self.git_panel.split) {
            self.toggle_split(cx);
        }
        self.git_panel.files = list_files.unwrap_or(self.git_panel.files);
        cx.notify();
        Ok(())
    }

    /// Reload what the view shows. An open patch or list of branches stays open.
    pub(in crate::views) fn refresh_git(&mut self, cx: &mut Context<Self>) {
        if self.git_panel.source_open() {
            self.reload_source(true, cx);
        } else {
            let (split, files) = (self.git_panel.split, self.git_panel.files);
            self.git_panel.clear();
            (self.git_panel.split, self.git_panel.files) = (split, files);
            self.refresh(cx);
        }
    }
}
