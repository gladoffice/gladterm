use super::*;
use std::fs;

fn snapshot(base: &Path) -> Snapshot {
    let root = base.join("project");
    fs::create_dir(&root).unwrap();
    Snapshot {
        root,
        dir: base.join("private"),
    }
}

fn results(index: &Snapshot) -> Option<Vec<(String, bool)>> {
    let mut hits = vec![];
    let result = index.visit(&AtomicBool::new(false), |path, dir| {
        hits.push((path.to_string_lossy().into_owned(), dir));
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
fn build_read_refresh_and_delete_a_private_names_only_snapshot() {
    let temp = tempfile::tempdir().unwrap();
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
    std::os::unix::fs::symlink(root, root.join("loop")).unwrap();
    assert!(results(&index).is_none());
    assert!(!index.dir.exists());
    let cancel = AtomicBool::new(false);
    let stats = index.build(&cancel).unwrap();
    assert_eq!(stats.entries, 2);
    let stored = fs::read(index.path()).unwrap();
    assert_eq!(stored.len() as u64, stats.bytes);
    assert!(!String::from_utf8_lossy(&stored).contains("body never"));
    assert!(files::private_dir(&index.dir));
    assert_eq!(index.path().metadata().unwrap().mode() & 0o077, 0);
    assert_eq!(
        results(&index).unwrap(),
        [("src".into(), true), ("src/窗口.rs".into(), false)]
    );
    fs::write(root.join("src/窗口.rs"), "edits change contents only").unwrap();
    assert!(results(&index).is_some());
    fs::rename(root.join("src/窗口.rs"), root.join("src/new.rs")).unwrap();
    assert!(results(&index).is_none());
    index.build(&cancel).unwrap();
    assert_eq!(results(&index).unwrap()[1].0, "src/new.rs");
    fs::write(root.join(".gitignore"), "src/\n").unwrap();
    assert!(results(&index).is_none());
    fs::remove_dir_all(root).unwrap();
    index.remove().unwrap();
    assert!(!index.path().exists());
}

#[test]
fn abort_refresh_keeps_the_old_snapshot_and_damaged_snapshots_produce_no_hits() {
    let temp = tempfile::tempdir().unwrap();
    let index = snapshot(temp.path());
    fs::write(index.root.join("name"), "").unwrap();
    index.build(&AtomicBool::new(false)).unwrap();
    let cancelled = AtomicBool::new(true);
    assert_eq!(
        index.build(&cancelled).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert!(results(&index).is_some());
    let mut corrupt = fs::read(index.path()).unwrap();
    *corrupt.last_mut().unwrap() ^= 1;
    fs::write(index.path(), &corrupt).unwrap();
    assert!(results(&index).is_none());
    fs::write(index.path(), &corrupt[..4]).unwrap();
    assert!(results(&index).is_none());
    index.build(&AtomicBool::new(false)).unwrap();
    assert_eq!(results(&index).unwrap(), [("name".into(), false)]);
    assert_eq!(fs::read_dir(index.dir).unwrap().count(), 1);
}

#[test]
fn sensitive_or_linked_roots_create_no_artifact() {
    let temp = tempfile::tempdir().unwrap();
    let mut index = snapshot(temp.path());
    let dir = index.root.join(".ssh");
    fs::create_dir(&dir).unwrap();
    let linked = index.root.join("linked");
    std::os::unix::fs::symlink(&index.root, &linked).unwrap();
    for path in [dir, linked] {
        index.root = path;
        assert!(index.build(&AtomicBool::new(false)).is_err());
    }
    assert!(!index.dir.exists());
}

#[test]
fn cancel_during_delivery_and_recheck_nested_ignore_rules() {
    let temp = tempfile::tempdir().unwrap();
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
    assert_eq!(index.build(&cancel).unwrap().entries, 2);
    assert!(!interrupted.exists());
    let mut delivered = 0;
    let err = index
        .visit(&cancel, |_, _| {
            delivered += 1;
            cancel.store(true, Relaxed);
            true
        })
        .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert_eq!(delivered, 1);
    fs::write(src.join(".ignore"), "*.rs\n").unwrap();
    assert!(results(&index).is_none());
    index.build(&AtomicBool::new(false)).unwrap();
    assert_eq!(results(&index).unwrap()[1].0, "src/note.txt");
}
