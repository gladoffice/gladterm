//! `gladterm git`
use super::{FilePath, Reply, file::OnOff, file::place};

choices! {
    pub enum GitFollow {
        Auto "auto",
        Fixed "fixed",
        Active "active",
        Files "files",
        Session "session",
    }
}

record! {
    pub struct GitFile {
        /// Letter of Git, such as M, A, D, R, ? or U
        pub status: String,
        /// Path inside the repository
        pub path: String,
        /// Path before a rename or copy
        pub previous: Option<String>,
        /// staged, changes, untracked or conflicts. Only in the status
        pub group: Option<String>,
    }
}

record! {
    /// One Git view.
    #[derive(Default)]
    pub struct GitView {
        /// Number of the view, for --view
        pub view: u64,
        /// Tab with the view, from 1
        pub tab: Option<usize>,
        /// Dock with the view: left, right or bottom
        pub dock: Option<String>,
        /// Whether the view is on the screen. A hidden view loads when it is shown
        pub visible: bool,
        /// Whether Git is still working
        pub loading: bool,
        /// Folder of the view
        pub folder: String,
        /// What the folder follows: auto, fixed, active, files, session or closed
        pub follow: String,
        /// The followed session, or the followed Files view
        pub source: Option<u64>,
        /// history, worktree, commit, compare, status, diff, blame or branches
        pub shows: String,
        /// Branch, in the status
        pub branch: Option<String>,
        /// The commit, or the newer version of a comparison
        pub commit: Option<String>,
        /// The older version of a comparison
        pub from: Option<String>,
        /// The view is limited to this file
        pub file: Option<String>,
        /// Whether old and new text are side by side
        pub split: bool,
        /// Whether the list of files covers the diff
        pub list_files: bool,
        /// Changed files: status, path, previous, group
        pub files: Vec<GitFile>,
        /// Whether the diff is cut because it is too long
        pub truncated: bool,
        /// Message in the view
        pub notice: Option<String>,
    }
}

impl GitView {
    fn lines(&self) -> String {
        let mut text = format!(
            "View {}, {}: {}\n  {}",
            self.view,
            place(self.tab, self.dock.as_deref(), self.visible),
            self.folder.escape_debug(),
            self.shows,
        );
        for (name, value) in [
            ("from", &self.from),
            ("commit", &self.commit),
            ("file", &self.file),
            ("branch", &self.branch),
        ] {
            if let Some(value) = value {
                text.push_str(&format!(", {name} {}", value.escape_debug()));
            }
        }
        if self.loading {
            text.push_str(", loading");
        }
        if self.truncated {
            text.push_str(", cut because it is long");
        }
        for file in &self.files {
            text.push_str(&format!("\n  {} ", file.status));
            if let Some(previous) = &file.previous {
                text.push_str(&format!("{} -> ", previous.escape_debug()));
            }
            text.push_str(&file.path.escape_debug().to_string());
            if let Some(group) = &file.group {
                text.push_str(&format!(" ({group})"));
            }
        }
        if let Some(notice) = &self.notice {
            text.push_str(&format!("\n  {notice}"));
        }
        text
    }
}

impl Reply for GitView {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.lines()
    }
}

record! {
    pub struct GitViews {
        /// Number of the window
        pub window: u64,
        /// One entry per Git view, as in `git show`
        pub views: Vec<GitView>,
    }
}

impl Reply for GitViews {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let views: Vec<_> = self.views.iter().map(GitView::lines).collect();
        views.join("\n")
    }
}

commands! {
    "git" "Show history, commits and changes in the Git view.";
    window {
        /// Show the Git view, or a commit in it.
        ///
        /// The result lists the changed files, not their text. For that, run git.
        Show "show" Layout on Window focus -> GitView, covers ["view.git"] {
            /// Commit, branch or tag.
            commit: Option<String> = "COMMIT",
            /// Show only this file.
            file: Option<FilePath> = "--file PATH",
            /// Folder in a repository. Without it, the one of the file or of the view.
            directory: Option<FilePath> = "--directory DIR",
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
        /// Show the changes of the work tree against the last commit, or between two versions.
        ///
        /// The result lists the changed files, not their text.
        Diff "diff" Layout on Window focus -> GitView, covers [] {
            /// Show only this file.
            file: Option<FilePath> = "PATH",
            /// Only what is staged for the file.
            staged: bool = "--staged",
            /// Only what is not staged for the file.
            unstaged: bool = "--unstaged",
            /// Older version: a commit, branch or tag.
            from: Option<String> = "--from VERSION",
            /// Newer version. Without it, HEAD.
            to: Option<String> = "--to VERSION",
            /// Folder in a repository. Without it, the one of the file or of the view.
            directory: Option<FilePath> = "--directory DIR",
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
        /// Show the commits of all branches, or those of a file.
        History "history" Layout on Window focus -> GitView, covers [] {
            /// Show only commits of this file.
            file: Option<FilePath> = "PATH",
            /// Folder in a repository. Without it, the one of the file or of the view.
            directory: Option<FilePath> = "--directory DIR",
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
        /// Show and list staged, changed and untracked files.
        Status "status" Layout on Window focus -> GitView, covers [] {
            /// Folder in a repository. Without it, the one of the view.
            directory: Option<FilePath> = "--directory DIR",
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
        /// Show who last changed each line of a file.
        Blame "blame" Layout on Window focus -> GitView, covers [] {
            /// File.
            file: FilePath = "PATH",
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
        /// List the Git views of a window with their state.
        Views "views" Layout on Window -> GitViews, covers [] {}
        /// Show another repository. The view then stays there.
        Folder "folder" Layout on Window -> GitView, covers [] {
            /// Folder in a repository.
            path: FilePath = "DIR",
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
        /// Choose what the folder of the Git view follows.
        Follow "follow" Layout on Window -> GitView, covers [] {
            /// Files or the terminal, nothing, the active terminal, a Files view or a session.
            follow: GitFollow = "WHAT",
            /// The session, for WHAT session.
            session: Option<u64> = "--session N",
            /// The Files view, for WHAT files.
            files: Option<u64> = "--files N",
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
        /// Change how a diff is shown.
        Set "set" Layout on Window -> GitView, covers [] {
            /// Old and new text side by side.
            split: Option<OnOff> = "--split ON",
            /// Show the list of changed files instead of the diff.
            list_files: Option<OnOff> = "--list-files ON",
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
        /// Read the repository again.
        Refresh "refresh" Layout on Window -> GitView, covers [] {
            /// Number of a Git view.
            view: Option<u64> = "--view N",
        }
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::super::{Code, find, parse};

    #[test]
    fn follow_knows_its_sources_only() {
        let words = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let spec = find("git follow").unwrap();
        assert!(parse(spec, &words(&["session", "--session", "3"])).is_ok());
        let error = parse(spec, &words(&["tab"])).unwrap_err();
        assert_eq!(error.code, Code::Usage);
        assert!(
            error.message.contains("auto, fixed, active"),
            "{}",
            error.message
        );
    }
}
