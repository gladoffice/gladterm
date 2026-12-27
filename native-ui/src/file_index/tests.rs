use super::*;
use std::fs;

fn snapshot(base: &Path) -> Snapshot {
    let root = base.join("project");
    fs::create_dir(&root).unwrap();
    Snapshot {
        root,
        format: storage::NAMES,
        dir: base.join("private"),
    }
}

/// The files in the private folder. Windows keeps a file for the lock there.
fn stored_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .filter(|entry| entry.as_ref().unwrap().file_name() != ".lock")
        .count()
}

fn results(index: &Snapshot) -> Option<Vec<(String, bool)>> {
    let mut hits = vec![];
    let result = index.visit(&AtomicBool::new(false), &[], |path, dir| {
        let name = path.to_string_lossy();
        #[cfg(windows)]
        let name = name.replace('\\', "/");
        hits.push((name.to_string(), dir));
        true
    });
    if let Ok(Some(stats)) = result {
        assert_eq!(hits.len() as u64, stats.entries);
        hits.sort();
        Some(hits)
    } else {
        assert!(hits.is_empty());
        None
    }
}

#[test]
fn rule_walk_indexes_nested_exceptions_and_counts_unsafe_folders() {
    files::test_rule_walk(|root| {
        let temp = files::tempdir().unwrap();
        let index = Snapshot {
            root: root.to_owned(),
            format: storage::NAMES,
            dir: temp.path().join("private"),
        };
        let stats = index.build(&[], &AtomicBool::new(false)).unwrap();
        assert_eq!(stats.skipped, 1 + usize::from(cfg!(unix)));
        let mut expected = vec![
            ("good".into(), true),
            ("good/keep.txt".into(), false),
            ("large".into(), true),
        ];
        if cfg!(unix) {
            expected.push(("pipe".into(), true));
        }
        assert_eq!(results(&index).unwrap(), expected);
    });
}

#[test]
fn build_read_refresh_and_delete_a_private_names_only_snapshot() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let root = &index.root;
    for dir in ["src", ".ssh", "credentials", "ignored"] {
        fs::create_dir(root.join(dir)).unwrap();
    }
    fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
    fs::write(root.join("src/窗口.rs"), "body never written to index").unwrap();
    fs::write(root.join(".ssh/unlisted"), "").unwrap();
    fs::write(root.join("credentials/unlisted"), "").unwrap();
    fs::write(root.join("ignored/unlisted"), "").unwrap();
    crate::platform::files::symlink(root, root.join("loop")).unwrap();
    assert!(results(&index).is_none());
    assert!(!index.dir.exists());
    let cancel = AtomicBool::new(false);
    let stats = index.build(&[], &cancel).unwrap();
    assert_eq!(stats.entries, 2);
    let stored = fs::read(index.path()).unwrap();
    assert_eq!(stored.len() as u64, stats.bytes);
    assert!(!String::from_utf8_lossy(&stored).contains("body never"));
    assert!(files::private_dir(&index.dir));
    assert_eq!(index.path().info().unwrap().mode() & 0o077, 0);
    assert_eq!(
        results(&index).unwrap(),
        [("src".into(), true), ("src/窗口.rs".into(), false)]
    );
    fs::write(root.join("src/窗口.rs"), "edits change contents only").unwrap();
    assert!(results(&index).is_some());
    fs::rename(root.join("src/窗口.rs"), root.join("src/new.rs")).unwrap();
    assert_eq!(results(&index).unwrap()[1].0, "src/new.rs");
    let name = Path::new("src").join("new.rs");
    assert!(
        String::from_utf8_lossy(&fs::read(index.path()).unwrap()).contains(name.to_str().unwrap())
    );
    fs::write(root.join(".gitignore"), "src/\n").unwrap();
    assert_eq!(
        results(&index).unwrap(),
        [("ignored".into(), true), ("ignored/unlisted".into(), false)]
    );
    fs::remove_dir_all(root).unwrap();
    index.remove().unwrap();
    assert!(!index.path().exists());
}

#[test]
fn abort_refresh_keeps_the_old_snapshot_and_damaged_snapshots_produce_no_hits() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    fs::write(index.root.join("name"), "").unwrap();
    index.build(&[], &AtomicBool::new(false)).unwrap();
    let cancelled = AtomicBool::new(true);
    assert_eq!(
        index.build(&[], &cancelled).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert!(results(&index).is_some());
    let mut corrupt = fs::read(index.path()).unwrap();
    *corrupt.last_mut().unwrap() ^= 1;
    fs::write(index.path(), &corrupt).unwrap();
    assert!(results(&index).is_none());
    fs::write(index.path(), &corrupt[..4]).unwrap();
    assert!(results(&index).is_none());
    index.build(&[], &AtomicBool::new(false)).unwrap();
    assert_eq!(results(&index).unwrap(), [("name".into(), false)]);
    assert_eq!(stored_files(&index.dir), 1);
}

#[test]
fn sensitive_or_linked_roots_create_no_artifact() {
    let temp = crate::platform::files::tempdir().unwrap();
    let mut index = snapshot(temp.path());
    let dir = index.root.join(".ssh");
    fs::create_dir(&dir).unwrap();
    let linked = index.root.join("linked");
    crate::platform::files::symlink(&index.root, &linked).unwrap();
    for path in [dir, linked] {
        index.root = path;
        assert!(index.build(&[], &AtomicBool::new(false)).is_err());
    }
    assert!(!index.dir.exists());
}

#[test]
fn cancel_during_delivery_and_recheck_nested_ignore_rules() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let src = index.root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join(".ignore"), "*.txt\n").unwrap();
    fs::write(src.join("source.rs"), "").unwrap();
    fs::write(src.join("note.txt"), "").unwrap();
    files::create_private_dir(&index.dir).unwrap();
    let interrupted = index.dir.join("names-old.building");
    fs::write(&interrupted, "").unwrap();
    let cancel = AtomicBool::new(false);
    assert_eq!(index.build(&[], &cancel).unwrap().entries, 2);
    assert!(!interrupted.exists());
    let mut delivered = 0;
    let err = index
        .visit(&cancel, &[], |_, _| {
            delivered += 1;
            cancel.store(true, Relaxed);
            true
        })
        .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert_eq!(delivered, 1);
    fs::write(src.join(".ignore"), "*.rs\n").unwrap();
    assert_eq!(results(&index).unwrap()[1].0, "src/note.txt");
}

#[test]
fn refresh_two_branches_and_leave_no_removed_or_duplicate_hits() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    for name in ["one", "one-other", "two"] {
        fs::create_dir_all(index.root.join(name).join("nested")).unwrap();
        fs::write(index.root.join(name).join("nested/file"), "").unwrap();
    }
    let cancel = AtomicBool::new(false);
    index.build(&[], &cancel).unwrap();
    fs::remove_dir_all(index.root.join("one/nested")).unwrap();
    fs::write(index.root.join("two/nested/new"), "").unwrap();
    let hits = results(&index).unwrap();
    assert_eq!(hits.len(), 8);
    assert!(!hits.iter().any(|(s, _)| s.starts_with("one/")));
    assert_eq!(
        hits.iter()
            .filter(|(s, _)| s == "one-other/nested/file")
            .count(),
        1
    );
    assert!(hits.iter().any(|(s, _)| s == "two/nested/new"));
    let stable = index.path().info().unwrap().ino();
    assert_eq!(results(&index).unwrap(), hits);
    assert_eq!(index.path().info().unwrap().ino(), stable);
    fs::write(temp.path().join(".ignore"), "two/\n").unwrap();
    assert!(
        !results(&index)
            .unwrap()
            .iter()
            .any(|(s, _)| s.starts_with("two"))
    );
}

#[test]
fn deleted_or_busy_index_is_never_recreated_by_an_inflight_query() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    index.build(&[], &cancel).unwrap();
    let mut previous = index.open().unwrap().unwrap();
    fs::write(index.root.join("new"), "").unwrap();
    let lock = index.lock().unwrap();
    assert!(results(&index).is_none());
    drop(lock);
    index.remove().unwrap();
    assert!(
        index
            .write(&index.root, &[], &cancel, Some(&mut previous))
            .is_err()
    );
    assert!(results(&index).is_none());
    assert!(!index.path().exists());
}

#[test]
fn replacing_the_root_does_not_store_new_names_without_consent() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    index.build(&[], &cancel).unwrap();
    let previous = fs::read(index.path()).unwrap();
    fs::rename(&index.root, temp.path().join("moved")).unwrap();
    fs::create_dir(&index.root).unwrap();
    fs::write(index.root.join("different"), "").unwrap();
    assert!(results(&index).is_none());
    assert_eq!(
        index.refresh(&[], &cancel).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(fs::read(index.path()).unwrap(), previous);
}

#[test]
#[ignore = "Creates 102,400 real files. Run with a private temporary HOME and XDG_STATE_HOME."]
fn benchmark_project_search() {
    use crate::project_search::{Options, search};
    use std::time::Instant;

    let temp = crate::platform::files::tempdir().unwrap();
    let root = temp.path();
    let index = Snapshot::new(root, storage::NAMES).unwrap();
    assert!(
        index.dir.starts_with(std::env::temp_dir()),
        "Use a temporary state directory"
    );
    let cancelled = AtomicBool::new(false);
    let source = "let example = 1234;\n".repeat(48);
    for project in 0..800 {
        let dir = root.join(format!("project{project}/src"));
        fs::create_dir_all(&dir).unwrap();
        for i in 0..128 {
            fs::write(dir.join(format!("{i}_file.rs")), &source).unwrap();
        }
    }
    let start = Instant::now();
    let stats = build(root, &cancelled).unwrap();
    assert_eq!(stats.entries, 104000);
    eprintln!(
        "{} entries, {} bytes, build {:?}",
        stats.entries,
        stats.bytes,
        start.elapsed()
    );
    let query = |term: &str, indexed: bool, contents: bool| {
        let opts = Options {
            root: root.into(),
            query: term.into(),
            indexed,
            contents,
            ..Default::default()
        };
        let mut count = 0;
        let begin = Instant::now();
        let report = search(opts, Default::default(), &cancelled, |_| {
            count += 1;
            true
        })
        .unwrap();
        let elapsed = begin.elapsed();
        assert_eq!(count, 1);
        assert_eq!(report.skipped, 0);
        assert_eq!(report.indexed, indexed);
        elapsed
    };
    fs::write(
        root.join("project53/src/123_file.rs"),
        "let needle = true;\n",
    )
    .unwrap();
    for round in 1..=3 {
        let live = query("project53/src/123", false, false);
        let saved = query("project53/src/123", true, false);
        let contents = query("needle", false, true);
        eprintln!(
            "Round {round}: live names {live:?}, indexed names {saved:?}, contents {contents:?}"
        );
    }
    fs::rename(
        root.join("project53/src/123_file.rs"),
        root.join("project53/src/renamed.rs"),
    )
    .unwrap();
    let refresh = query("renamed.rs", true, false);
    let begin = Instant::now();
    index.build(&[], &cancelled).unwrap();
    eprintln!(
        "Refresh plus query {refresh:?}, full rebuild alone {:?}",
        begin.elapsed()
    );
    index.remove().unwrap();
}

#[test]
fn excluded_subtrees_stay_private_across_search_refreshes() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    let src = index.root.join("src");
    let hidden = src.join("private");
    let notes = index.root.join("notes");
    fs::create_dir_all(&hidden).unwrap();
    fs::write(hidden.join("secret.txt"), "").unwrap();
    fs::write(src.join("private-notes"), "").unwrap();
    fs::write(&notes, "").unwrap();
    let outside = temp.path().join("unrelated-scope");
    let stats = index
        .build(&[hidden.clone(), hidden, outside], &cancel)
        .unwrap();
    assert_eq!(stats.entries, 3);
    let bytes = fs::read(index.path()).unwrap();
    let saved = String::from_utf8_lossy(&bytes);
    assert!(!saved.contains("secret.txt"));
    assert!(!saved.contains("unrelated-scope"));
    fs::write(src.join("new"), "").unwrap();
    assert_eq!(
        results(&index).unwrap(),
        [
            ("notes".into(), false),
            ("src".into(), true),
            ("src/new".into(), false),
            ("src/private-notes".into(), false)
        ]
    );
    let mut hits = vec![];
    index
        .visit(&cancel, std::slice::from_ref(&notes), |path, _| {
            hits.push(path.to_owned());
            true
        })
        .unwrap()
        .unwrap();
    assert_eq!(hits.len(), 3);
    assert!(hits.iter().all(|path| path.starts_with("src")));
    assert_eq!(results(&index).unwrap().len(), 3);
    // Only the manager can relax an existing exclusion.
    assert_eq!(index.refresh(&[notes], &cancel).unwrap().entries, 5);
    assert!(
        results(&index)
            .unwrap()
            .iter()
            .any(|(s, _)| s == "src/private/secret.txt")
    );
    assert_eq!(index.refresh(&[], &cancel).unwrap().entries, 6);
}

#[test]
fn inventory_lists_deleted_roots_without_recreating_them() {
    let temp = crate::platform::files::tempdir().unwrap();
    let mut index = snapshot(temp.path());
    index.dir = temp.path().join(storage::NAMES.dir);
    let cancel = AtomicBool::new(false);
    assert!(storage::list_in(temp.path()).unwrap().is_empty());
    assert_eq!(
        index.refresh(&[], &cancel).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert!(!index.dir.exists());
    fs::write(index.root.join("test.rs"), "").unwrap();
    let stats = index.build(&[], &cancel).unwrap();
    let location = index.path();
    let mut stale = fs::read(&location).unwrap();
    stale[0] ^= 1;
    fs::write(&location, stale).unwrap();
    assert!(storage::list_in(temp.path()).unwrap().is_empty());
    assert_eq!(index.build(&[], &cancel).unwrap(), stats);
    assert_eq!(index.path(), location);
    assert_eq!(stored_files(&index.dir), 1);
    fs::write(index.dir.join("incomplete.paths"), b"bad").unwrap();
    crate::platform::files::symlink(index.path(), index.dir.join("link.paths")).unwrap();
    fs::remove_dir_all(&index.root).unwrap();
    assert_eq!(
        storage::list_in(temp.path()).unwrap(),
        [(index.root.clone(), false, stats)]
    );
    assert_eq!(
        index.refresh(&[], &cancel).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert!(!index.root.exists());
    index.remove().unwrap();
    assert!(storage::list_in(temp.path()).unwrap().is_empty());
}

#[test]
fn exclusion_of_root_or_parent_rejects_build_before_writing() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    for excluded in [index.root.clone(), temp.path().to_owned()] {
        assert_eq!(
            index.build(&[excluded], &cancel).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
    assert!(!index.dir.exists());
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_is_skipped_until_access_is_granted() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return;
    }
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let locked = index.root.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("inner"), "").unwrap();
    fs::write(index.root.join("name"), "").unwrap();
    let access = |mode| fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
    access(0);
    let stats = index.build(&[], &AtomicBool::new(false));
    let found = results(&index);
    access(0o700);
    assert_eq!(stats.unwrap().skipped, 1);
    assert_eq!(
        found.unwrap(),
        [("locked".into(), true), ("name".into(), false)]
    );
    let found = results(&index).unwrap();
    assert!(found.contains(&("locked/inner".into(), false)));
}
