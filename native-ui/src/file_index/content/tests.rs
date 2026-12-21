use super::*;
use std::{fs, os::unix::fs::symlink};

fn snapshot(base: &Path) -> Snapshot {
    let root = base.join("project");
    fs::create_dir(&root).unwrap();
    Snapshot {
        root,
        dir: base.join("private"),
        format: CONTENT,
    }
}

#[test]
fn literal_filters_keep_unicode_equivalents_and_cross_block_matches() {
    let temp = tempfile::tempdir().unwrap();
    let index = snapshot(temp.path());
    let file = index.root.join("input");
    let other = index.root.join("other");
    let cancel = AtomicBool::new(false);
    let source = format!("{}窗口缩放\nfoo KeY ſigma ΔΈΛΤΑ\n", "x".repeat(65535));
    fs::write(&file, source).unwrap();
    fs::write(&other, "xx").unwrap();
    assert_eq!(create(&index, &cancel).unwrap().entries, 2);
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
    let temp = tempfile::tempdir().unwrap();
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
    let stats = create(&index, &cancel).unwrap();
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
    let temp = tempfile::tempdir().unwrap();
    let index = snapshot(temp.path());
    let cancel = AtomicBool::new(false);
    fs::write(index.root.join("sample"), "body text").unwrap();
    create(&index, &cancel).unwrap();
    let mut bytes = fs::read(index.path()).unwrap();
    let stopped = AtomicBool::new(true);
    assert_eq!(
        create(&index, &stopped).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert_eq!(fs::read(index.path()).unwrap(), bytes);
    assert!(load(&index, "body", false, &stopped).is_err());
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(index.path(), bytes).unwrap();
    assert!(load(&index, "body", false, &cancel).unwrap().is_none());
}
