//! Looks for a text in all files of the folder. The walk goes by path, but each
//! file is opened below the open folder and without following a link.
#[path = "host_rules.rs"]
mod rules;
use super::{FILE, LONGEST_PATH, descend, step};
use gladterm_control::{
    files::{Cut, MATCHES, MATCHES_PAGE, Match, Matches, PART, Search},
    search::{Hit, Query, Source, is_virtual, scan, walk},
};
use std::{
    fs::File,
    io,
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

pub(super) const TIME: Duration = Duration::from_secs(60);
/// The window learns about the first matches after this time at the latest.
const WAIT: Duration = Duration::from_millis(300);

/// A search on threads of its own. They end with the process, which ends with the
/// connection.
pub(super) struct Running {
    found: Receiver<Match>,
    skipped: Arc<AtomicUsize>,
    many: Arc<AtomicBool>,
    late: Arc<AtomicBool>,
    end: Instant,
}

/// Open a file below the folder.
fn open(root: &OwnedFd, relative: &Path) -> io::Result<File> {
    let path = relative.to_str().ok_or(io::ErrorKind::InvalidFilename)?;
    let names: Vec<_> = path.split('/').collect();
    let (name, folders) = names.split_last().unwrap();
    let file = File::from(step(descend(root, folders)?, name, FILE)?);
    // A search must not download every file of iCloud Drive.
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const SF_DATALESS: u32 = 0x4000_0000;
        if file.metadata()?.st_flags() & SF_DATALESS != 0 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
    }
    Ok(file)
}

impl Running {
    /// `path` leads to `root`.
    pub fn start(root: &OwnedFd, path: &str, what: Search, time: Duration) -> io::Result<Self> {
        let compile = if what.names {
            Query::names
        } else {
            Query::contents
        };
        let query = compile(
            &what.query,
            what.case_sensitive,
            what.whole_word,
            what.regex,
        )
        .map_err(io::Error::other)?;
        let (root, path) = (root.try_clone()?, PathBuf::from(path));
        if is_virtual(&path) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // All matches fit, so the disk never waits for the line.
        let (send, found) = sync_channel(MATCHES);
        let running = Self {
            found,
            skipped: Arc::default(),
            many: Arc::default(),
            late: Arc::default(),
            end: Instant::now() + time,
        };
        let (skipped, end) = (running.skipped.clone(), running.end);
        let (many, late) = (running.many.clone(), running.late.clone());
        thread::spawn(move || {
            // Linux gives this to the thread and those that it starts.
            let _ = rustix::process::nice(10);
            let mut count = 0;
            let mut emit = |hit: Hit| {
                if count == MATCHES {
                    many.store(true, Relaxed);
                    return false;
                }
                count += 1;
                let below = hit.path.strip_prefix(&path).ok().and_then(Path::to_str);
                let found = Match {
                    // `open` has refused other names.
                    path: below.unwrap_or_default().into(),
                    folder: hit.directory,
                    line: hit.line.unwrap_or_default(),
                    column: hit.column,
                    text: hit.text,
                    start: hit.matched.start,
                    end: hit.matched.end,
                };
                send.send(found).is_ok()
            };
            let Ok(below) = root.try_clone() else {
                skipped.fetch_add(1, Relaxed);
                return;
            };
            let rules = rules::Rules::new(
                below,
                path.clone(),
                what.hidden,
                what.ignored,
                skipped.clone(),
            );
            // `Rules` decides what is hidden or ignored, so the walk opens no rules.
            let none = |_: &Path| Err(io::ErrorKind::Unsupported.into());
            scan(
                &mut walk(
                    &path,
                    true,
                    true,
                    skipped.clone(),
                    none,
                    move |path, folder| {
                        path.to_str().is_none_or(|name| name.len() <= LONGEST_PATH)
                            && rules.allow(path, folder)
                    },
                ),
                &path,
                &query,
                None,
                &skipped,
                &|| {
                    let over = Instant::now() >= end;
                    if over {
                        late.store(true, Relaxed);
                    }
                    over
                },
                &|_, relative| open(&root, relative).map(Source::File),
                &mut emit,
            );
        });
        Ok(running)
    }

    /// Wait a moment for the next ones. No answer is much larger than a part of a
    /// file, because typed characters share the line with it.
    pub fn matches(&mut self) -> Matches {
        let until = Instant::now() + WAIT;
        let (mut matches, mut size) = (Vec::new(), 0);
        let mut more = true;
        while matches.len() < MATCHES_PAGE && size < PART {
            let left = until.saturating_duration_since(Instant::now());
            match self.found.recv_timeout(left) {
                Ok(found) => {
                    size += found.path.len() + found.text.len();
                    matches.push(found);
                }
                // A disk that hangs never notices that the time is over.
                Err(RecvTimeoutError::Timeout) => {
                    if Instant::now() >= self.end + WAIT {
                        self.late.store(true, Relaxed);
                        more = false;
                    }
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    more = false;
                    break;
                }
            }
        }
        let cut = if self.many.load(Relaxed) {
            Some(Cut::Many)
        } else {
            self.late.load(Relaxed).then_some(Cut::Time)
        };
        Matches {
            matches,
            more,
            skipped: self.skipped.load(Relaxed),
            cut: cut.filter(|_| !more),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Window;
    use super::*;
    use serde_json::{Value, json};
    use std::{fs, os::unix::fs::symlink};

    fn search(query: &str) -> Value {
        json!({"op":"search", "query":query, "names":false, "case_sensitive":false, "whole_word":false,
            "regex":false, "hidden":false, "ignored":false})
    }

    /// All answers to one search.
    fn all(window: &mut Window, request: Value) -> (Vec<Match>, Matches) {
        let mut answer = window.ask(request);
        let mut found = Vec::new();
        loop {
            let mut page: Matches =
                serde_json::from_value(answer.clone()).unwrap_or_else(|_| panic!("{answer}"));
            assert!(page.matches.len() <= MATCHES_PAGE);
            found.append(&mut page.matches);
            if !page.more {
                found.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
                return (found, page);
            }
            assert!(page.cut.is_none());
            answer = window.ask(json!({"op":"matches"}));
        }
    }

    fn places(found: &[Match]) -> Vec<(&str, usize)> {
        found.iter().map(|m| (m.path.as_str(), m.line)).collect()
    }

    #[test]
    fn a_search_finds_lines_below_the_folder_and_nothing_behind_a_link() {
        let mut window = Window::new();
        let project = window.project();
        let outside = window.1.path().join("outside");
        for folder in [&outside, &project.join("src"), &project.join(".git")] {
            fs::create_dir(folder).unwrap();
            fs::write(folder.join("a.rs"), "one\n  \u{4e2d} Needle\n").unwrap();
        }
        fs::write(project.join(".gitignore"), "ignored\n").unwrap();
        fs::write(project.join("ignored"), "needle").unwrap();
        fs::write(project.join(".hidden"), "needle").unwrap();
        symlink(&outside, project.join("folder")).unwrap();
        symlink(outside.join("a.rs"), project.join("file")).unwrap();
        let (found, end) = all(&mut window, search("needle"));
        assert_eq!(places(&found), [("src/a.rs", 2)]);
        assert_eq!((end.skipped, end.cut), (0, None));
        let hit = &found[0];
        assert_eq!((hit.column, &hit.text[hit.start..hit.end]), (6, "Needle"));
        // One connection, one search.
        window.refused(search("one"));

        let mut window = window.again();
        let mut every = search("needle");
        every["hidden"] = json!(true);
        every["ignored"] = json!(true);
        let (found, _) = all(&mut window, every);
        assert_eq!(
            places(&found),
            [(".hidden", 1), ("ignored", 1), ("src/a.rs", 2)]
        );
        let mut window = window.again();
        let mut exact = search("needle");
        exact["case_sensitive"] = json!(true);
        assert!(all(&mut window, exact).0.is_empty());
    }

    #[test]
    fn rules_apply_from_the_project_only_and_never_through_a_link() {
        let mut window = Window::new();
        let project = window.project();
        let write = |path: &str, text: &str| {
            let path = project.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let outside = window.1.path().join("rules");
        fs::write(&outside, "*.txt\n").unwrap();
        // Git would read this one for a project inside its repository.
        fs::write(window.1.path().join(".gitignore"), "*.txt\n").unwrap();
        symlink(&outside, project.join(".ignore")).unwrap();
        write("found.txt", "needle");
        write(".gitignore", "*.log\n/build/\n!.shown\n");
        write("a.log", "needle");
        write("build/a", "needle");
        write("src/build/a", "needle");
        write(".shown", "needle");
        write("src/.gitignore", "!keep.log\n");
        write("src/keep.log", "needle");
        // Another repository inside has rules of its own.
        write("other/.git/info/exclude", "private\n");
        write("other/private", "needle");
        write("other/b.log", "needle");
        write("other/.ignore", "*.md\n");
        write("other/c.md", "needle");
        let (found, end) = all(&mut window, search("needle"));
        assert_eq!(
            places(&found),
            [
                (".shown", 1),
                ("found.txt", 1),
                ("other/b.log", 1),
                ("src/build/a", 1),
                ("src/keep.log", 1)
            ]
        );
        // The link is told.
        assert_eq!(end.skipped, 1);
    }

    #[test]
    fn a_search_can_look_at_names_only() {
        let mut window = Window::new();
        let project = window.project();
        fs::create_dir_all(project.join("needles")).unwrap();
        fs::write(project.join("needles/other"), "needle").unwrap();
        fs::write(project.join("my-needle.rs"), "").unwrap();
        let mut names = search("needle");
        names["names"] = json!(true);
        let (found, _) = all(&mut window, names);
        let found: Vec<_> = found
            .iter()
            .map(|m| (&*m.path, m.folder, m.line, &m.text[m.start..m.end]))
            .collect();
        assert_eq!(
            found,
            [
                ("my-needle.rs", false, 0, "needle"),
                ("needles", true, 0, "needle")
            ]
        );
    }

    #[test]
    fn a_file_or_folder_swapped_for_a_link_is_not_opened() {
        let window = Window::new();
        let project = window.project();
        let secret = window.1.path().join("secret");
        fs::create_dir(&secret).unwrap();
        fs::write(secret.join("a"), "secret").unwrap();
        fs::create_dir(project.join("real")).unwrap();
        fs::write(project.join("real/a"), "fine").unwrap();
        // As if the links had come right after the walk had seen the names.
        symlink(&secret, project.join("way")).unwrap();
        symlink(secret.join("a"), project.join("real/b")).unwrap();
        let root = super::super::root(project.canonicalize().unwrap().to_str().unwrap()).unwrap();
        assert!(open(&root, Path::new("real/a")).is_ok());
        for path in ["way/a", "real/b"] {
            let error = open(&root, Path::new(path)).unwrap_err();
            assert_eq!(error.to_string(), super::super::LINK);
        }
    }

    #[test]
    fn many_matches_come_in_pages_up_to_a_limit_that_is_told() {
        let mut window = Window::new();
        let file = window.project().join("many");
        fs::write(&file, "needle\n".repeat(MATCHES)).unwrap();
        let (found, end) = all(&mut window, search("needle"));
        assert_eq!((found.len(), end.cut), (MATCHES, None));
        let mut window = window.again();
        fs::write(&file, "needle\n".repeat(MATCHES + 1)).unwrap();
        let (found, end) = all(&mut window, search("needle"));
        assert_eq!((found.len(), end.cut), (MATCHES, Some(Cut::Many)));
        // Long lines fill an answer sooner.
        let mut window = window.again();
        fs::write(
            &file,
            ("needle".to_owned() + &"x".repeat(900) + "\n").repeat(200),
        )
        .unwrap();
        let first: Matches = serde_json::from_value(window.ask(search("needle"))).unwrap();
        assert!(first.more && first.matches.len() < MATCHES_PAGE);
    }

    #[test]
    fn a_search_says_that_its_time_was_over_or_that_it_could_not_read_a_file() {
        let window = Window::new();
        let project = window.project().canonicalize().unwrap();
        let path = project.to_str().unwrap();
        fs::write(project.join("a"), "needle").unwrap();
        let root = super::super::root(path).unwrap();
        let what = || Search {
            query: "needle".into(),
            ..Search::default()
        };
        let mut running = Running::start(&root, path, what(), Duration::ZERO).unwrap();
        let end = running.matches();
        assert!(end.matches.is_empty() && !end.more);
        assert_eq!(end.cut, Some(Cut::Time));
        // A file that is no text has no matches, but one that cannot be read counts.
        fs::write(project.join("large"), "x".repeat(33 << 20)).unwrap();
        fs::write(project.join("binary"), "\0needle").unwrap();
        let mut running = Running::start(&root, path, what(), TIME).unwrap();
        let mut found = 0;
        let end = loop {
            let page = running.matches();
            found += page.matches.len();
            if !page.more {
                break page;
            }
        };
        assert_eq!((found, end.skipped, end.cut), (1, 1, None));
    }

    #[test]
    fn a_bad_pattern_and_a_folder_of_the_system_are_refused() {
        let mut window = Window::new();
        let mut bad = search("[");
        bad["regex"] = json!(true);
        window.refused(bad);
        window.refused(json!({"op":"matches"}));
        #[cfg(target_os = "linux")]
        {
            let mut system = Window::connect();
            system.ask(json!({"op":"open", "folder":"/proc"}));
            system.refused(search("needle"));
        }
    }
}
