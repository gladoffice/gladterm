//! Which entries of the listed folders Git ignores. The rules are compared
//! here, and Git only names the tracked files among the matches. Nothing is
//! read inside an ignored folder that is not open.
use super::super::{Entry, Views, data::git::status};
use crate::platform::process;
use gpui::{Context, Task, prelude::*};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// Positions of the ignored entries in a listing, in ascending order.
pub(super) type Ignored = Arc<Vec<u32>>;

/// What counts for the entries of one folder.
struct Scope {
    top: PathBuf,
    /// The first file with a matching rule decides.
    rules: Vec<Arc<Gitignore>>,
    /// A rule matches the folder itself or one above it.
    ignored: bool,
    /// The ignore file of the folder also matches itself, as in caches of tools.
    closed: bool,
}

impl Scope {
    fn matches(&self, path: &Path, is_dir: bool) -> bool {
        let mut found = self.rules.iter().map(|rules| rules.matched(path, is_dir));
        found
            .find(|found| !found.is_none())
            .is_some_and(|found| found.is_ignore())
    }
}

/// The rules read so far. A new one sees the current files.
#[derive(Default)]
pub(in crate::views) struct Rules(HashMap<PathBuf, Option<Arc<Scope>>>);

/// The entries of one folder that match a rule.
pub(in crate::views) struct Matches {
    folder: PathBuf,
    scope: Arc<Scope>,
    entries: Vec<(u32, PathBuf)>,
}

fn read(folder: &Path, file: &Path) -> Option<Arc<Gitignore>> {
    let mut rules = GitignoreBuilder::new(folder);
    // A missing file or a wrong line leaves the other rules valid.
    let _ = rules.add(file);
    let rules = rules.build().ok()?;
    (!rules.is_empty()).then(|| Arc::new(rules))
}

impl Rules {
    fn scope(&mut self, folder: &Path) -> Option<Arc<Scope>> {
        if let Some(known) = self.0.get(folder) {
            return known.clone();
        }
        let scope = self.read_scope(folder).map(Arc::new);
        self.0.insert(folder.to_owned(), scope.clone());
        scope
    }

    fn read_scope(&mut self, folder: &Path) -> Option<Scope> {
        let own = |above: Vec<_>| {
            let own = read(folder, &folder.join(".gitignore"));
            let closed = own.as_ref().is_some_and(|rules| {
                let itself = rules.matched(folder.join(".gitignore"), false);
                itself.is_ignore()
            });
            (own.into_iter().chain(above).collect(), closed)
        };
        if let Some(valid) = status::starts(folder) {
            if !valid {
                return None;
            }
            let others = status::excludes(folder);
            let (rules, closed) = own(others.iter().filter_map(|f| read(folder, f)).collect());
            return Some(Scope {
                top: folder.to_owned(),
                rules,
                ignored: false,
                closed,
            });
        }
        let above = self.scope(folder.parent()?)?;
        let ignored = above.ignored || above.matches(folder, true);
        let (rules, closed) = own(above.rules.clone());
        Some(Scope {
            top: above.top.clone(),
            rules,
            ignored,
            closed,
        })
    }

    /// None if Git ignores nothing in this folder.
    pub fn matches<'a>(
        &mut self,
        folder: &Path,
        entries: impl Iterator<Item = (&'a Path, bool)>,
    ) -> Option<Matches> {
        let scope = self.scope(folder)?;
        let entries: Vec<_> = (0..)
            .zip(entries)
            .filter(|(_, (path, is_dir))| scope.ignored || scope.matches(path, *is_dir))
            .map(|(i, (path, _))| (i, path.to_owned()))
            .collect();
        (!entries.is_empty()).then(|| Matches {
            folder: folder.to_owned(),
            scope,
            entries,
        })
    }

    /// For a folder that is still being read. Tracked files that match a rule
    /// follow with the complete list.
    pub fn guess(&mut self, folder: &Path, entries: &[Arc<Entry>]) -> Ignored {
        let found = self.matches(folder, listed(entries));
        found
            .filter(|found| !found.scope.ignored && !found.scope.closed)
            .map(|found| Arc::new(found.entries.into_iter().map(|(i, _)| i).collect()))
            .unwrap_or_default()
    }

    pub fn find(&mut self, folder: &Path, entries: &[Arc<Entry>]) -> Ignored {
        let found = self.matches(folder, listed(entries));
        Arc::new(untracked(vec![found]).remove(0))
    }
}

fn listed(entries: &[Arc<Entry>]) -> impl Iterator<Item = (&Path, bool)> {
    entries.iter().map(|e| (e.path.as_path(), e.is_dir))
}

/// Drop the tracked files and the folders with tracked files from the matches.
/// An ignored folder without any shows everything, because the user opened it.
/// Asks Git once for each repository. Without its answer the rules decide.
pub(in crate::views) fn untracked(found: Vec<Option<Matches>>) -> Vec<Vec<u32>> {
    let mut questions = HashMap::<&Path, Vec<&Path>>::new();
    for found in found.iter().flatten() {
        let paths = questions.entry(&found.scope.top).or_default();
        // One question about the folder is faster than many about its files.
        if found.scope.ignored || found.scope.closed || found.entries.len() > 100 {
            paths.push(&found.folder);
        } else {
            paths.extend(found.entries.iter().map(|(_, path)| path.as_path()));
        }
    }
    let tracked: HashSet<_> = questions
        .into_iter()
        .flat_map(|(top, paths)| status::tracked(top, &paths))
        .collect();
    let rest = |found: &Matches| {
        let own = found.scope.ignored || found.scope.closed;
        if own && !tracked.contains(&found.folder) {
            return Vec::new();
        }
        let entries = found.entries.iter();
        entries
            .filter(|(_, path)| !tracked.contains(path))
            .map(|(i, _)| *i)
            .collect()
    };
    let found = found.iter();
    found
        .map(|found| found.as_ref().map(rest).unwrap_or_default())
        .collect()
}

/// Compare the rules again after a change, because one ignore file counts for
/// many folders.
#[derive(Default)]
pub(in crate::views) struct Refresh {
    task: Option<Task<()>>,
    // Files changed since the running comparison started.
    dirty: bool,
    /// The pane does not hide the ignored entries yet.
    pub pending: bool,
    /// Folders outside the tree with rules for it or the index.
    pub watch: HashSet<PathBuf>,
}

type Listing = (PathBuf, Arc<Vec<Arc<Entry>>>);

fn compare(root: &Path, folders: &[Listing]) -> (Vec<Ignored>, HashSet<PathBuf>) {
    let mut rules = Rules::default();
    let found = folders
        .iter()
        .map(|(folder, entries)| rules.matches(folder, listed(entries)))
        .collect();
    let ignored = untracked(found).into_iter().map(Arc::new).collect();
    let mut watch = HashSet::new();
    if let Some(scope) = rules.scope(root) {
        let above = root.ancestors().skip(1);
        watch.extend(
            above
                .take_while(|dir| dir.starts_with(&scope.top))
                .map(Path::to_owned),
        );
        watch.extend(status::rule_folders(&scope.top));
    }
    (ignored, watch)
}

impl Views {
    pub(super) fn queue_ignored(&mut self, cx: &mut Context<Self>) {
        if !self.visible || self.look.ignored {
            return;
        }
        self.ignoring.dirty = true;
        if self.ignoring.task.is_some() {
            return;
        }
        // The user waits for the first comparison after the switch.
        let mut pause = Duration::from_millis(if self.ignoring.pending { 0 } else { 100 });
        let cancel = process::CancelOnDrop::default();
        self.ignoring.task = Some(cx.spawn(async move |this, cx| {
            loop {
                async_io::Timer::after(pause).await;
                let Ok((root, folders)) = this.update(cx, |v, _| {
                    // A first listing may still use the old switch.
                    v.ignoring.dirty = v.dirs.values().any(|dir| !dir.complete);
                    let dirs = v.dirs.iter().filter(|(_, dir)| dir.complete);
                    let folders = dirs.map(|(path, d)| (path.clone(), d.contents.entries.clone()));
                    (v.root.clone(), folders.collect::<Vec<Listing>>())
                }) else {
                    return;
                };
                let started = Instant::now();
                let flag = cancel.flag();
                let (folders, (ignored, watch)) = cx
                    .background_spawn(async move {
                        process::cancelable(flag, || {
                            let found = compare(&root, &folders);
                            (folders, found)
                        })
                    })
                    .await;
                // Keep a large repository from using a core while files change.
                pause = (started.elapsed() * 4)
                    .clamp(Duration::from_millis(250), Duration::from_secs(5));
                let again = this.update(cx, |v, cx| {
                    v.show_ignored(folders, ignored, watch, cx);
                    if !v.ignoring.dirty {
                        v.ignoring.task = None;
                        v.ignoring.pending = false;
                    }
                    v.ignoring.dirty
                });
                if !again.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn show_ignored(
        &mut self,
        folders: Vec<Listing>,
        ignored: Vec<Ignored>,
        watch: HashSet<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        for ((path, entries), ignored) in folders.into_iter().zip(ignored) {
            let Some(dir) = self.dirs.get_mut(&path) else {
                continue;
            };
            // A running listing may have read the old rules.
            let current = Arc::ptr_eq(&dir.contents.entries, &entries);
            self.ignoring.dirty |= dir.task.is_some() || !current;
            if current && dir.contents.ignored != ignored {
                dir.contents.ignored = ignored;
                dir.contents.arranged = None;
                changed = true;
            }
        }
        if changed {
            self.counts.outdate_all();
            self.sorting = None;
            self.arrange_folders(cx);
        }
        if self.ignoring.watch != watch {
            self.ignoring.watch = watch;
            if self.monitor.is_some() {
                self.sync_watches(cx);
            }
        }
    }

    /// The switch changed.
    pub(super) fn ignored_switched(&mut self, cx: &mut Context<Self>) {
        self.ignoring = Refresh::default();
        if self.look.ignored {
            if self.monitor.is_some() {
                self.sync_watches(cx);
            }
        } else if self.visible {
            self.ignoring.pending = true;
            self.queue_ignored(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::{
        data::{self, tests::run_git},
        stats::count_all,
    };
    use std::fs;

    #[test]
    fn git_rules_hide_untracked_entries_only() {
        let dir = tempfile::tempdir().unwrap();
        let base = crate::platform::files::canonicalize(dir.path()).unwrap();
        let top = base.join("project");
        let write = |path: &str, text: &str| {
            let path = top.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let shown = |folder: &str| {
            let folder = top.join(folder);
            let entries = data::list_directory(&folder, |_| {}).unwrap();
            let ignored = Rules::default().find(&folder, &entries);
            let names: Vec<_> = (0..)
                .zip(&entries)
                .filter(|(i, _)| !ignored.contains(i))
                .map(|(_, e)| e.path.file_name().unwrap().to_str().unwrap().to_owned())
                .collect();
            let counts = count_all(vec![folder], true, false);
            assert_eq!(counts[0].1, Some(names.len() as u64));
            names
        };
        write(".gitignore", "target/\n*.log\n/build/\n!kept.log\n");
        write("a.log", "");
        write("kept.log", "");
        write("tracked.log", "");
        write("target/debug/out", "");
        write("build/tracked", "");
        write("build/new", "");
        write("src/.gitignore", "*.tmp\n!a.log\n");
        write("src/a.log", "");
        write("src/a.tmp", "");
        write("src/b.log", "");
        write("src/target", "a file");
        write("cache/.gitignore", "*\n");
        write("cache/entry", "");
        // The rules mean nothing without a repository.
        assert_eq!(shown("").len(), 8);

        run_git(&top, &["init", "-q"]);
        write(".git/info/exclude", "private\n");
        write("private", "");
        run_git(&top, &["add", "-f", "tracked.log", "build/tracked"]);
        assert_eq!(
            shown(""),
            [
                "build",
                "cache",
                "src",
                ".gitignore",
                "kept.log",
                "tracked.log"
            ]
        );
        assert_eq!(shown("src"), [".gitignore", "a.log", "target"]);
        assert_eq!(shown("build"), ["tracked"]);
        // The user opened an ignored folder, so it is not empty.
        assert_eq!(shown("target"), ["debug"]);
        assert_eq!(shown("target/debug"), ["out"]);
        assert_eq!(shown("cache"), [".gitignore", "entry"]);

        // Many matches lead to the same answer as a few.
        for i in 0..150 {
            write(&format!("many/{i}.log"), "");
        }
        run_git(&top, &["add", "-f", "many/7.log"]);
        assert_eq!(shown("many"), ["7.log"]);

        // The repository can name another file with rules for everything.
        write("own", "src\n");
        run_git(&top, &["config", "core.excludesFile", "own"]);
        assert!(!shown("").contains(&"src".into()));

        // A linked worktree shares the private rules.
        run_git(&top, &["commit", "-qm", "base"]);
        run_git(&top, &["worktree", "add", "-q", "../linked"]);
        let linked = base.join("linked");
        fs::write(linked.join("private"), "").unwrap();
        let entries = data::list_directory(&linked, |_| {}).unwrap();
        let ignored = Rules::default().find(&linked, &entries);
        let hidden = ignored.iter().map(|&i| &entries[i as usize].path);
        assert!(hidden.eq([&linked.join("private")]));
        let (_, watch) = compare(&linked.join("build"), &[]);
        assert!(watch.contains(&linked) && watch.contains(&top.join(".git/info")));
    }

    #[test]
    #[ignore = "benchmark: run with --release -- --ignored --nocapture"]
    fn benchmark_large_folder() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..20_000 {
            let end = if i % 2 == 0 { "o" } else { "c" };
            fs::write(dir.path().join(format!("{i}.{end}")), "").unwrap();
        }
        fs::write(dir.path().join(".gitignore"), "*.o\nnode_modules/\n").unwrap();
        run_git(dir.path(), &["init", "-q"]);
        run_git(dir.path(), &["add", "."]);
        let time = |text: &str, run: &dyn Fn()| {
            let mut times: Vec<_> = (0..9)
                .map(|_| {
                    let start = Instant::now();
                    run();
                    start.elapsed()
                })
                .collect();
            times.sort();
            println!("{text}: {:?}", times[4]);
        };
        let entries = data::list_directory(dir.path(), |_| {}).unwrap();
        time("list 20,000 entries", &|| {
            data::list_directory(dir.path(), |_| {}).unwrap();
        });
        time("find 10,000 ignored", &|| {
            assert_eq!(Rules::default().find(dir.path(), &entries).len(), 10_000);
        });
        time("compare the rules only", &|| {
            Rules::default()
                .matches(dir.path(), listed(&entries))
                .unwrap();
        });
    }
}
