use super::*;
use std::{fs, os::unix::fs::symlink};

fn snapshot(base: &Path) -> Snapshot {
    let root = base.join("project");
    fs::create_dir(&root).unwrap();
    Snapshot {
        root,
        dir: base.join(CONTENT.dir),
        format: CONTENT,
    }
}

#[test]
fn literal_filters_keep_unicode_equivalents_and_cross_block_matches() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let file = index.root.join("input");
    let other = index.root.join("other");
    let cancel = AtomicBool::new(false);
    let source = format!("{}窗口缩放\nfoo KeY ſigma ΔΈΛΤΑ\n", "x".repeat(65535));
    fs::write(&file, source).unwrap();
    fs::write(&other, "xx").unwrap();
    assert_eq!(create(&index, &[], false, &cancel).unwrap().entries, 2);
    for term in ["窗口缩放", "x窗口", "缩", "FOO", "key", "SIGMA", "δέλτα"] {
        let filter = load(&index, term, false, &cancel).unwrap().unwrap();
        assert!(!filter.contains(&file.metadata().unwrap()), "{term}");
        assert!(filter.contains(&other.metadata().unwrap()), "{term}");
    }
    assert!(load(&index, "xx", false, &cancel).unwrap().is_none());
    let filter = load(&index, "changed", false, &cancel).unwrap().unwrap();
    assert!(filter.contains(&other.metadata().unwrap()));
    fs::write(&other, "changed").unwrap();
    assert!(!filter.contains(&other.metadata().unwrap()));
}

#[test]
fn private_signatures_exclude_sensitive_paths_and_leave_utf16_live() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    for name in [".ssh", "credentials", "ignored"] {
        fs::create_dir(index.root.join(name)).unwrap();
        fs::write(index.root.join(name).join("example"), "must not be indexed").unwrap();
    }
    fs::write(index.root.join(".ignore"), "ignored/\n").unwrap();
    let utf16 = index.root.join("utf16");
    fs::write(
        &utf16,
        "\u{feff}title"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let path = index.root.join("private-filename");
    fs::write(&path, "private-body").unwrap();
    symlink(path, index.root.join("link")).unwrap();
    let stats = create(&index, &[], false, &cancel).unwrap();
    assert_eq!(stats.entries, 1);
    let encoded = fs::read(index.path()).unwrap();
    assert_eq!(stats.bytes, encoded.len() as u64);
    assert!(!String::from_utf8_lossy(&encoded).contains("private-"));
    assert_eq!(index.path().metadata().unwrap().mode() & 0o077, 0);
    let filter = load(&index, "other", true, &cancel).unwrap().unwrap();
    assert!(!filter.contains(&utf16.metadata().unwrap()));
    index.remove().unwrap();
    assert!(load(&index, "title", false, &cancel).unwrap().is_none());
}

#[test]
fn cancelled_rebuild_keeps_the_index_and_corruption_disables_exclusions() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    fs::write(index.root.join("sample"), "body text").unwrap();
    create(&index, &[], false, &cancel).unwrap();
    let mut bytes = fs::read(index.path()).unwrap();
    let stopped = AtomicBool::new(true);
    assert_eq!(
        create(&index, &[], false, &stopped).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert_eq!(fs::read(index.path()).unwrap(), bytes);
    assert!(load(&index, "body", false, &stopped).is_err());
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(index.path(), bytes).unwrap();
    assert_eq!(
        load(&index, "body", false, &cancel).err().unwrap().kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
fn refresh_opens_only_changed_files_and_preserves_a_current_snapshot() {
    #[cfg(target_os = "linux")]
    use inotify::{Inotify, WatchMask};
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    let unchanged = index.root.join("same");
    let changed = index.root.join("changed");
    let deleted = index.root.join("deleted");
    fs::write(&unchanged, "leave me alone").unwrap();
    fs::write(&changed, "before").unwrap();
    fs::write(&deleted, "old").unwrap();
    let stats = create(&index, &[], false, &cancel).unwrap();
    assert_eq!(
        super::super::storage::list_in(temp.path()).unwrap(),
        [(index.root.clone(), true, stats)]
    );
    let id = index.path().metadata().unwrap().ino();
    #[cfg(target_os = "linux")]
    let mut watch = Inotify::init().unwrap();
    #[cfg(target_os = "linux")]
    watch.watches().add(&unchanged, WatchMask::OPEN).unwrap();
    assert_eq!(create(&index, &[], true, &cancel).unwrap(), stats);
    assert_eq!(index.path().metadata().unwrap().ino(), id);

    fs::write(&changed, "changed content").unwrap();
    fs::remove_file(deleted).unwrap();
    let added = index.root.join("new");
    fs::write(&added, "new").unwrap();
    assert_eq!(create(&index, &[], true, &cancel).unwrap().entries, 3);
    assert_ne!(index.path().metadata().unwrap().ino(), id);
    #[cfg(target_os = "linux")]
    assert!(
        matches!(watch.read_events(&mut [0;1024]),Err(error) if error.kind()==io::ErrorKind::WouldBlock)
    );
    let absent = load(&index, "unrelated", false, &cancel).unwrap().unwrap();
    for path in [&unchanged, &added, &changed] {
        assert!(absent.contains(&path.metadata().unwrap()));
    }
    let fresh = load(&index, "changed", false, &cancel).unwrap().unwrap();
    assert!(!fresh.contains(&changed.metadata().unwrap()));
}

#[test]
fn refresh_drops_excluded_subtrees_and_counts_hard_links_independently() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    let exclude = index.root.join("draft");
    let public = index.root.join("drafts");
    fs::create_dir(&exclude).unwrap();
    fs::create_dir(&public).unwrap();
    let secret = exclude.join("private");
    let linked = public.join("source");
    fs::write(&secret, "unpublished").unwrap();
    fs::write(&linked, "visible").unwrap();
    fs::hard_link(&linked, exclude.join("copy")).unwrap();
    let scope = std::slice::from_ref(&exclude);
    assert_eq!(create(&index, scope, false, &cancel).unwrap().entries, 1);
    assert_eq!(create(&index, &[], true, &cancel).unwrap().entries, 3);
    assert_eq!(create(&index, scope, true, &cancel).unwrap().entries, 1);
    let result = load(&index, "unrelated", false, &cancel).unwrap().unwrap();
    assert!(result.contains(&linked.metadata().unwrap()));
    assert!(!result.contains(&secret.metadata().unwrap()));
    assert_eq!(
        create(&index, std::slice::from_ref(&index.root), true, &cancel)
            .unwrap_err()
            .kind(),
        io::ErrorKind::PermissionDenied
    );
    index.remove().unwrap();
    assert_eq!(
        create(&index, &[], true, &cancel).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert!(!index.path().exists());
}

#[test]
fn refresh_never_reuses_a_damaged_snapshot_or_replaced_root() {
    let temp = crate::platform::files::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    fs::write(index.root.join("input"), "stable").unwrap();
    create(&index, &[], false, &cancel).unwrap();
    let file = index.path();
    let original = fs::read(&file).unwrap();
    let mut damaged = original.clone();
    *damaged.last_mut().unwrap() ^= 1;
    fs::write(&file, &damaged).unwrap();
    assert_eq!(
        create(&index, &[], true, &cancel).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(fs::read(&file).unwrap(), damaged);
    fs::write(&file, &original).unwrap();
    fs::rename(&index.root, temp.path().join("moved")).unwrap();
    fs::create_dir(&index.root).unwrap();
    fs::write(index.root.join("other"), "new root").unwrap();
    assert_eq!(
        create(&index, &[], true, &cancel).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert_eq!(fs::read(&file).unwrap(), original);
}
