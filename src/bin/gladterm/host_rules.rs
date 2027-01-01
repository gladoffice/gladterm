//! What the rule files of a project leave out of a search. Each is opened below
//! the folder without following a link, and none outside the folder counts. The
//! walker itself would read them by path.
use super::{super::descend, open};
use gladterm_control::search::{
    Match, RULE_FILE_LIMIT,
    gitignore::{Gitignore, GitignoreBuilder},
};
use rustix::fs::{AtFlags, Dev, fstat, statat};
use std::{
    collections::HashMap,
    io::{self, Read},
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    sync::{
        Arc, RwLock,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

/// The rules in one folder.
struct Folder {
    /// Git rules of the folders above do not count in another repository.
    git: bool,
    ignore: Gitignore,
    gitignore: Gitignore,
    exclude: Gitignore,
}

pub(super) struct Rules {
    pub root: OwnedFd,
    /// Leads to `root`.
    pub path: PathBuf,
    pub hidden: bool,
    pub ignored: bool,
    /// Also counts rule files that could not be read.
    pub skipped: Arc<AtomicUsize>,
    /// The file system of `root`.
    device: Option<Dev>,
    /// Only folders that have rules.
    folders: RwLock<HashMap<PathBuf, Folder>>,
}

impl Rules {
    pub fn new(
        root: OwnedFd,
        path: PathBuf,
        hidden: bool,
        ignored: bool,
        skipped: Arc<AtomicUsize>,
    ) -> Self {
        let rules = Self {
            device: fstat(&root).ok().map(|root| root.st_dev),
            root,
            path,
            hidden,
            ignored,
            skipped,
            folders: RwLock::default(),
        };
        rules.enter(&rules.path);
        rules
    }

    /// Whether the search goes to this path. The walk asks about a folder before
    /// it asks about what is inside.
    pub fn allow(&self, path: &Path, folder: bool) -> bool {
        if path == self.path {
            return true;
        }
        let hidden = || {
            let name = path.file_name().unwrap_or_default();
            !self.hidden && name.as_encoded_bytes().starts_with(b".")
        };
        let allowed = match self.verdict(path, folder) {
            Match::None => !hidden(),
            Match::Ignore(()) => false,
            Match::Whitelist(()) => true,
        };
        if allowed && folder {
            self.enter(path);
        }
        allowed
    }

    fn verdict(&self, path: &Path, folder: bool) -> Match<()> {
        let folders = self.folders.read().unwrap();
        let (mut ignore, mut git, mut exclude) = (Match::None, Match::None, Match::None);
        let mut inside = true;
        let above = path.ancestors().skip(1);
        for rules in above
            .take_while(|above| above.starts_with(&self.path))
            .filter_map(|above| folders.get(above))
        {
            let ask = |rules: &Gitignore| rules.matched(path, folder).map(|_| ());
            ignore = ignore.or(ask(&rules.ignore));
            if inside {
                git = git.or(ask(&rules.gitignore));
                exclude = exclude.or(ask(&rules.exclude));
            }
            inside &= !rules.git;
        }
        ignore.or(git).or(exclude)
    }

    fn enter(&self, folder: &Path) {
        let Some(relative) = folder
            .strip_prefix(&self.path)
            .ok()
            .filter(|path| !self.ignored && path.to_str().is_some())
        else {
            return;
        };
        let names: Vec<_> = relative.iter().filter_map(|name| name.to_str()).collect();
        let Ok(at) = descend(&self.root, &names) else {
            return;
        };
        // The walk does not go to another file system, and a network can be slow.
        if fstat(&at).ok().map(|at| at.st_dev) != self.device {
            return;
        }
        let git = statat(&at, ".git", AtFlags::SYMLINK_NOFOLLOW).is_ok();
        let read = |name: &str| {
            let mut rules = GitignoreBuilder::new(folder);
            let text = self.read(&relative.join(name));
            for line in text.trim_start_matches('\u{feff}').lines() {
                // Git passes over a wrong line, too.
                let _ = rules.add_line(None, line);
            }
            rules.build().unwrap_or_else(|_| Gitignore::empty())
        };
        let rules = Folder {
            git,
            ignore: read(".ignore"),
            gitignore: read(".gitignore"),
            exclude: if git {
                read(".git/info/exclude")
            } else {
                Gitignore::empty()
            },
        };
        let lists = [&rules.ignore, &rules.gitignore, &rules.exclude];
        if git || lists.iter().any(|list| !list.is_empty()) {
            let mut folders = self.folders.write().unwrap();
            folders.insert(folder.to_owned(), rules);
        }
    }

    /// Empty if there is no such file. Without one that cannot be read, the
    /// search finds more, and the window says that something was skipped.
    fn read(&self, relative: &Path) -> String {
        let text = open(&self.root, relative).and_then(|file| {
            let mut bytes = Vec::new();
            let info = file.metadata()?;
            if info.is_dir() {
                return Ok(bytes);
            }
            if info.is_file() {
                file.take(RULE_FILE_LIMIT + 1).read_to_end(&mut bytes)?;
            }
            if !info.is_file() || bytes.len() as u64 > RULE_FILE_LIMIT {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(bytes)
        });
        match text {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) => {
                let none = [io::ErrorKind::NotFound, io::ErrorKind::NotADirectory];
                if !none.contains(&error.kind()) {
                    self.skipped.fetch_add(1, Relaxed);
                }
                String::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_on_another_file_system_are_not_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap();
        let inside = path.join("mounted");
        std::fs::create_dir(&inside).unwrap();
        std::fs::write(inside.join(".gitignore"), "a\n").unwrap();
        let root = super::super::super::root(path.to_str().unwrap()).unwrap();
        let mut rules = Rules::new(root, path, false, false, Arc::default());
        let own = rules.device.unwrap();
        // As if the folder were on another one.
        rules.device = Some(own + 1);
        rules.enter(&inside);
        assert!(rules.folders.read().unwrap().is_empty());
        rules.device = Some(own);
        rules.enter(&inside);
        assert!(!rules.allow(&inside.join("a"), false));
    }
}
