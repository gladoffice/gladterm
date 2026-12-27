//! Which entries of the listed folders Git ignores. The rules are compared
//! here, and Git only names the tracked files among the matches. Nothing is
//! read inside an ignored folder that is not open.
use super::super::{
    Entry, Views,
    data::{self, git::status},
};
use super::Contents;
use crate::platform::process;
use gpui::{Context, Task, prelude::*};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::{
    collections::HashMap,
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
    fold: bool,
    /// The settings of the repository could be read.
    known: bool,
    /// A rule matches the folder itself or one above it.
    ignored: bool,
    /// The ignore file of the folder also matches itself.
    own: bool,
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
pub(in crate::views) struct Rules {
    known: HashMap<PathBuf, Option<Arc<Scope>>>,
    pub patience: Duration,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            known: HashMap::new(),
            patience: process::PATIENCE,
        }
    }
}

/// The entries of one folder that match a rule.
pub(in crate::views) struct Matches {
    folder: PathBuf,
    scope: Arc<Scope>,
    entries: Vec<(u32, PathBuf)>,
    /// The rules exclude everything in the folder.
    whole: bool,
}

impl Matches {
    /// Until Git names the tracked files, only few of which match a rule.
    fn guess(&self) -> Vec<u32> {
        if self.whole {
            return Vec::new();
        }
        self.entries.iter().map(|(i, _)| *i).collect()
    }
}

/// Folders whose files say what counts for a listed one.
#[derive(Clone, Default)]
pub(in crate::views) struct Places {
    /// Those above it in the repository.
    pub above: Vec<PathBuf>,
    /// Those of Git, with the index and the private rules.
    pub git: Vec<PathBuf>,
    /// The number of files with rules.
    pub rules: usize,
}

/// What a listing knows about its ignored entries.
#[derive(Default)]
pub(in crate::views) struct Found {
    pub ignored: Ignored,
    pub places: Places,
    /// Git has not named the tracked files yet.
    pub open: bool,
}

fn parse(folder: &Path, text: &[u8], fold: bool) -> Option<Arc<Gitignore>> {
    let mut rules = GitignoreBuilder::new(folder);
    let _ = rules.case_insensitive(fold);
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
    for line in text.split(|&b| b == b'\n') {
        // A wrong line leaves the other rules valid.
        if let Ok(line) = std::str::from_utf8(line) {
            let _ = rules.add_line(None, line.strip_suffix('\r').unwrap_or(line));
        }
    }
    let rules = rules.build().ok()?;
    (!rules.is_empty()).then(|| Arc::new(rules))
}

impl Rules {
    /// Opening a folder does not wait long for Git.
    pub fn quick() -> Self {
        Self {
            patience: Duration::from_millis(100),
            ..Self::default()
        }
    }

    fn scope(&mut self, folder: &Path) -> Option<Arc<Scope>> {
        if let Some(known) = self.known.get(folder) {
            return known.clone();
        }
        let scope = self.read_scope(folder).map(Arc::new);
        self.known.insert(folder.to_owned(), scope.clone());
        scope
    }

    fn read_scope(&mut self, folder: &Path) -> Option<Scope> {
        let mut scope = match status::starts(folder) {
            Some(false) => return None,
            Some(true) => {
                let setup = status::setup(folder, self.patience);
                let known = setup.is_some();
                let setup = setup.unwrap_or_default();
                let rules = setup.rules.iter();
                Scope {
                    top: folder.to_owned(),
                    rules: rules.filter_map(|r| parse(folder, r, setup.fold)).collect(),
                    fold: setup.fold,
                    known,
                    ignored: false,
                    own: false,
                }
            }
            None => {
                let above = self.scope(folder.parent()?)?;
                Scope {
                    top: above.top.clone(),
                    rules: above.rules.clone(),
                    fold: above.fold,
                    known: above.known,
                    ignored: above.ignored || above.matches(folder, true),
                    own: false,
                }
            }
        };
        let own = status::folder_rules(folder);
        if let Some(own) = own.and_then(|own| parse(folder, &own, scope.fold)) {
            let itself = own.matched(folder.join(".gitignore"), false);
            scope.own = itself.is_ignore();
            scope.rules.insert(0, own);
        }
        Some(scope)
    }

    /// Whether a folder excludes everything in itself, as caches of tools do.
    /// Git then calls the folder ignored, but not a repository of its own.
    fn closed(&mut self, folder: &Path) -> bool {
        if process::load_canceled() {
            return false;
        }
        let Some(scope) = self.scope(folder).filter(|s| s.own && s.top != folder) else {
            return false;
        };
        std::fs::read_dir(folder).is_ok_and(|mut entries| {
            entries.all(|entry| {
                entry.is_ok_and(|entry| match data::listed(&entry) {
                    Ok(Some(kind)) => scope.matches(&entry.path(), kind.is_dir()),
                    other => other.is_ok(),
                })
            })
        })
    }

    /// None if Git ignores nothing in this folder.
    pub fn matches<'a>(
        &mut self,
        folder: &Path,
        entries: impl Iterator<Item = (&'a Path, bool)>,
    ) -> Option<Matches> {
        let scope = self.scope(folder)?;
        let mut count = 0;
        let mut found = Vec::new();
        for (i, (path, is_dir)) in (0..).zip(entries) {
            count += 1;
            if scope.ignored || scope.matches(path, is_dir) || is_dir && self.closed(path) {
                found.push((i, path.to_owned()));
            }
        }
        (!found.is_empty() || !scope.known).then(|| Matches {
            folder: folder.to_owned(),
            whole: scope.ignored || scope.own && found.len() == count,
            scope,
            entries: found,
        })
    }

    /// For a folder that is still being read.
    pub fn guess(&mut self, folder: &Path, entries: &[Arc<Entry>]) -> Ignored {
        let found = self.matches(folder, listed(entries));
        Arc::new(found.map(|found| found.guess()).unwrap_or_default())
    }

    /// A new listing asks Git at once. A later one keeps what the `old` one
    /// shows until the comparison after the change.
    pub fn find(&mut self, folder: &Path, entries: &[Arc<Entry>], old: Option<&Contents>) -> Found {
        let found = [self.matches(folder, listed(entries))];
        let answer = match old {
            Some(_) if found[0].is_some() => None,
            _ => untracked(&found, self.patience).remove(0),
        };
        let open = answer.is_none();
        let ignored = answer.unwrap_or_else(|| {
            let [Some(found)] = &found else {
                return Vec::new();
            };
            let entries = found.entries.iter();
            entries
                .filter(|(_, path)| {
                    let known = old.and_then(|old| old.ignores(path));
                    known.unwrap_or(!found.whole)
                })
                .map(|(i, _)| *i)
                .collect()
        });
        Found {
            ignored: Arc::new(ignored),
            places: self.places(folder),
            open,
        }
    }

    fn places(&mut self, folder: &Path) -> Places {
        let Some(scope) = self.scope(folder) else {
            return Places::default();
        };
        let above = folder.ancestors().skip(1);
        let above = above.take_while(|dir| dir.starts_with(&scope.top));
        Places {
            above: above.map(Path::to_owned).collect(),
            git: status::rule_folders(&scope.top).collect(),
            rules: scope.rules.len(),
        }
    }
}

fn listed(entries: &[Arc<Entry>]) -> impl Iterator<Item = (&Path, bool)> {
    entries.iter().map(|e| (e.path.as_path(), e.is_dir))
}

/// Drop the tracked files and the folders with tracked files from the matches.
/// An ignored folder without any shows everything, because the user opened it.
/// Asks Git once for each repository. None for a folder without its answer.
pub(in crate::views) fn untracked(
    found: &[Option<Matches>],
    patience: Duration,
) -> Vec<Option<Vec<u32>>> {
    let mut questions = HashMap::<&Path, (bool, Vec<&Path>)>::new();
    for found in found.iter().flatten().filter(|found| found.scope.known) {
        let (fold, paths) = questions.entry(&found.scope.top).or_default();
        *fold = found.scope.fold;
        // One question about the folder is faster than many about its files.
        if found.whole || found.entries.len() > 100 {
            paths.push(&found.folder);
        } else {
            paths.extend(found.entries.iter().map(|(_, path)| path.as_path()));
        }
    }
    let answers: HashMap<_, _> = questions
        .into_iter()
        .map(|(top, (fold, paths))| (top, status::tracked(top, &paths, fold, patience)))
        .collect();
    let rest = |found: &Option<Matches>| {
        let Some(found) = found else {
            return Some(Vec::new());
        };
        let tracked = answers.get(&*found.scope.top)?.as_ref()?;
        let tracked = |path: &Path| tracked.contains(&status::key(path, found.scope.fold));
        if found.whole && !tracked(&found.folder) {
            return Some(Vec::new());
        }
        let entries = found.entries.iter();
        let ignored = entries.filter(|(_, path)| !tracked(path));
        Some(ignored.map(|(i, _)| *i).collect())
    };
    found.iter().map(rest).collect()
}

/// Compare the rules again after a change, because one ignore file counts for
/// many folders.
#[derive(Default)]
pub(in crate::views) struct Refresh {
    task: Option<Task<()>>,
    // Files changed since the running comparison started.
    dirty: bool,
}

type Listing = (PathBuf, Arc<Vec<Arc<Entry>>>);

fn compare(folders: &[Listing]) -> Vec<(Ignored, Places)> {
    let mut rules = Rules::default();
    let found: Vec<_> = folders
        .iter()
        .map(|(folder, entries)| rules.matches(folder, listed(entries)))
        .collect();
    let ignored = untracked(&found, rules.patience).into_iter();
    folders
        .iter()
        .zip(ignored)
        // Unknown files stay visible.
        .map(|((folder, _), ignored)| (Arc::new(ignored.unwrap_or_default()), rules.places(folder)))
        .collect()
}

impl Views {
    /// The user waits for Git, after the switch or for a new folder.
    pub(super) fn unanswered(&self) -> bool {
        let mut dirs = self.dirs.iter();
        !self.look.ignored && dirs.any(|(path, dir)| dir.open && !self.hides(path))
    }

    pub(super) fn queue_ignored(&mut self, cx: &mut Context<Self>) {
        if !self.visible || self.look.ignored {
            return;
        }
        self.ignoring.dirty = true;
        if self.ignoring.task.is_some() {
            return;
        }
        let mut pause = Duration::from_millis(if self.unanswered() { 0 } else { 100 });
        let cancel = process::CancelOnDrop::default();
        self.ignoring.task = Some(cx.spawn(async move |this, cx| {
            loop {
                async_io::Timer::after(pause).await;
                let Ok(folders) = this.update(cx, |v, _| {
                    v.ignoring.dirty = false;
                    let dirs = v.dirs.iter();
                    dirs.filter(|(path, dir)| dir.complete && !v.hides(path))
                        .map(|(path, dir)| (path.clone(), dir.contents.entries.clone()))
                        .collect::<Vec<Listing>>()
                }) else {
                    return;
                };
                let started = Instant::now();
                let flag = cancel.flag();
                let (folders, found) = cx
                    .background_spawn(async move {
                        process::cancelable(flag, || {
                            let found = compare(&folders);
                            (folders, found)
                        })
                    })
                    .await;
                // Keep a large repository from using a core while files change.
                pause = (started.elapsed() * 4)
                    .clamp(Duration::from_millis(250), Duration::from_secs(5));
                let again = this.update(cx, |v, cx| {
                    v.show_ignored(folders, found, cx);
                    if !v.ignoring.dirty {
                        v.ignoring.task = None;
                    }
                    v.finish_reveal();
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
        found: Vec<(Ignored, Places)>,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        for ((path, entries), (ignored, places)) in folders.into_iter().zip(found) {
            let Some(dir) = self.dirs.get_mut(&path) else {
                continue;
            };
            // A folder that always changes must not make the user wait forever.
            dir.open = false;
            changed |= dir.contents.places.rules != places.rules;
            dir.contents.places = places;
            let current = Arc::ptr_eq(&dir.contents.entries, &entries);
            self.ignoring.dirty |= !current;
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
        self.sync_watches(cx);
    }

    /// The switch changed.
    pub(super) fn ignored_switched(&mut self, cx: &mut Context<Self>) {
        self.ignoring = Refresh::default();
        if self.visible && !self.look.ignored {
            for dir in self.dirs.values_mut() {
                dir.open = true;
            }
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
            let ignored = Rules::default().find(&folder, &entries, None).ignored;
            let names: Vec<_> = (0..)
                .zip(&entries)
                .filter(|(i, _)| !ignored.contains(i))
                .map(|(_, e)| e.path.file_name().unwrap().to_str().unwrap().to_owned())
                .collect();
            let counts = count_all(vec![folder], true, false, false);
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
            ["build", "src", ".gitignore", "kept.log", "tracked.log"]
        );
        assert_eq!(shown("src"), [".gitignore", "a.log", "target"]);
        assert_eq!(shown("build"), ["tracked"]);
        // The user opened an ignored folder, so it is not empty.
        assert_eq!(shown("target"), ["debug"]);
        assert_eq!(shown("target/debug"), ["out"]);
        assert_eq!(shown("cache"), [".gitignore", "entry"]);
        // Only a folder that excludes everything is ignored itself.
        write("some/.gitignore", ".gitignore\n*.o\n");
        write("some/a.c", "");
        write("some/a.o", "");
        assert_eq!(shown("some"), ["a.c"]);
        write("nested/.gitignore", "*\n");
        run_git(&top.join("nested"), &["init", "-q"]);
        assert!(shown("").contains(&"nested".into()));
        run_git(&top, &["add", "-f", "cache/entry"]);
        assert!(shown("").contains(&"cache".into()));
        assert_eq!(shown("cache"), ["entry"]);

        // Many matches lead to the same answer as a few.
        for i in 0..150 {
            write(&format!("many/{i}.log"), "");
        }
        run_git(&top, &["add", "-f", "many/7.log"]);
        assert_eq!(shown("many"), ["7.log"]);

        // Names can differ from the index where case does not matter.
        run_git(&top, &["config", "core.ignorecase", "false"]);
        write("case/One.log", "");
        run_git(&top, &["add", "-f", "case/One.log"]);
        fs::rename(top.join("case/One.log"), top.join("case/one.LOG")).unwrap();
        write("case/two.LOG", "");
        write("case/Größe Ä.log", "");
        run_git(&top, &["add", "-f", "case/Größe Ä.log"]);
        fs::rename(top.join("case/Größe Ä.log"), top.join("case/größe ä.log")).unwrap();
        assert_eq!(shown("case"), ["one.LOG", "two.LOG"]);
        run_git(&top, &["config", "core.ignorecase", "yes"]);
        assert_eq!(shown("case"), ["größe ä.log", "one.LOG"]);
        run_git(&top, &["config", "core.ignorecase", "false"]);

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
        let found = Rules::default().find(&linked, &entries, None);
        let hidden = found.ignored.iter().map(|&i| &entries[i as usize].path);
        assert!(hidden.eq([&linked.join("private")]));
        let (_, places) = &compare(&[(linked.join("build"), Default::default())])[0];
        assert_eq!(places.above, [linked]);
        assert!(places.git.contains(&top.join(".git/info")));
    }

    #[test]
    fn unknown_files_and_unusual_rules_hide_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let top = crate::platform::files::canonicalize(dir.path()).unwrap();
        let hidden = || {
            let entries = data::list_directory(&top, |_| {}).unwrap();
            let found = Rules::default().find(&top, &entries, None);
            (found.ignored.len(), found.open)
        };
        run_git(&top, &["init", "-q"]);
        fs::write(top.join("a.log"), "").unwrap();
        let rules = top.join(".gitignore");
        fs::write(&rules, b"\xef\xbb\xbfcaf\xe9\n*.log\r\n").unwrap();
        assert_eq!(hidden(), (1, false));
        fs::write(&rules, "*.log\n#".repeat(200_000)).unwrap();
        assert_eq!(hidden(), (0, false));
        fs::rename(&rules, top.join("rules")).unwrap();
        fs::write(top.join("rules"), "*.log\n").unwrap();
        crate::platform::files::symlink("rules", &rules).unwrap();
        assert_eq!(hidden(), (0, false));
        // The private rules can be a link to a file, but never a device.
        let private = top.join(".git/info/exclude");
        fs::remove_file(&private).unwrap();
        crate::platform::files::symlink(top.join("rules"), &private).unwrap();
        assert_eq!(hidden(), (1, false));
        run_git(&top, &["config", "core.excludesFile", "/dev/zero"]);
        assert_eq!(hidden(), (1, false));

        // Settings that cannot be read say nothing about the rules.
        let config = top.join(".git/config");
        let good = fs::read(&config).unwrap();
        fs::remove_file(&rules).unwrap();
        fs::write(&rules, "*.log\n").unwrap();
        fs::write(&config, "[core]\n\texcludesFile").unwrap();
        assert_eq!(hidden(), (1, true));
        let entries = Arc::new(data::list_directory(&top, |_| {}).unwrap());
        assert!(compare(&[(top.clone(), entries)])[0].0.is_empty());
        fs::write(&config, good).unwrap();

        // Without the index nobody knows which files are tracked.
        fs::write(top.join(".git/index"), "damaged").unwrap();
        let entries = Arc::new(data::list_directory(&top, |_| {}).unwrap());
        assert!(Rules::default().find(&top, &entries, None).open);
        assert!(compare(&[(top.clone(), entries)])[0].0.is_empty());
        assert_eq!(
            count_all(vec![top.clone()], true, false, false)[0].1,
            Some(3)
        );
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
            let found = Rules::default().find(dir.path(), &entries, None);
            assert_eq!(found.ignored.len(), 10_000);
        });
        for ignored in [true, false] {
            let look = crate::views::look::Look {
                ignored,
                ..Default::default()
            };
            time(&format!("open the folder, ignored {ignored}"), &|| {
                Contents::load(dir.path(), &look, None, |_| ()).unwrap();
            });
            let old = Contents::load(dir.path(), &look, None, |_| ()).unwrap().0;
            time(&format!("list it again, ignored {ignored}"), &|| {
                Contents::load(dir.path(), &look, Some(&old), |_| ()).unwrap();
            });
        }
    }
}
