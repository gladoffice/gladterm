use super::*;
use std::{fs, process::Command};

#[test]
fn exclusions_refresh_and_deletion() {
    // Pin state in a child before starting any threads. Other unit tests can
    // use their own paths concurrently without mutating process environment.
    let Ok(home) = std::env::var("GLADTERM_MANAGER_TEST_HOME") else {
        let home = crate::platform::files::tempdir().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .env("HOME", home.path())
            .env("XDG_STATE_HOME", home.path())
            .env("GLADTERM_MANAGER_TEST_HOME", home.path())
            .current_dir(home.path())
            .args([
                "--exact",
                "file_index::manager::tests::exclusions_refresh_and_deletion",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        assert!(home.path().join("project/public.txt").is_file());
        return;
    };
    let dir = directory().unwrap();
    assert!(dir.starts_with(&home));
    let before = load().unwrap();
    assert!(before.entries.is_empty() && !before.automatic && !dir.exists());
    let root = Path::new(&home).join("project");
    let hidden = root.join("private");
    fs::create_dir_all(&hidden).unwrap();
    fs::write(root.join("public.txt"), "public text").unwrap();
    fs::write(hidden.join("personal.txt"), "personal text").unwrap();
    let alias = Path::new(&home).join("alias");
    crate::platform::files::symlink(&root, &alias).unwrap();

    let cancel = AtomicBool::new(false);
    let run = |op| apply(op, &cancel).unwrap();
    for contents in [false, true] {
        run(Action::Build(root.clone(), contents));
    }
    run(Action::Build(hidden.clone(), false));
    let catalog = run(Action::Exclude(alias.join("private")));
    assert_eq!(catalog.excluded, std::slice::from_ref(&hidden));
    assert_eq!(catalog.entries.len(), 2);
    assert!(
        catalog
            .entries
            .iter()
            .all(|e| e.root == root && e.stats.entries == 1)
    );
    assert!(files::private_dir(&dir));
    assert_eq!(dir.join("policy.json").info().unwrap().mode() & 0o077, 0);
    let mut names = vec![];
    super::super::visit(&root, &cancel, |path, _| {
        names.push(path.to_owned());
        true
    })
    .unwrap()
    .unwrap();
    assert_eq!(names, [Path::new("public.txt")]);
    let refusal = |path| explain(&apply(Action::Build(path, true), &cancel).unwrap_err());
    let excluded = format!(
        "{} is excluded. Remove it from Excluded folders first.",
        hidden.display()
    );
    assert_eq!(refusal(hidden.clone()), excluded);
    let link = "Choose the folder itself, not a link to it.";
    assert_eq!(refusal(alias), link);
    let keys = Path::new(&home).join(".ssh");
    fs::create_dir(&keys).unwrap();
    let private = "GladTerm does not index private or system folders.";
    assert_eq!(refusal(keys), private);
    let denied = explain(&io::ErrorKind::PermissionDenied.into());
    assert!(denied.starts_with("Check your state directory permissions"));
    let restored = run(Action::Include(hidden));
    assert!(restored.excluded.is_empty());
    assert_eq!(restored.entries.len(), 2);
    assert_eq!(restored.entries[0].stats.entries, 3);
    assert_eq!(restored.entries[1].stats.entries, 2);

    run(Action::Automatic(true));
    run(Action::Delete(root.clone(), true));
    fs::write(root.join("extra.txt"), "extra").unwrap();
    refresh(&dir).unwrap();
    let catalog = load().unwrap();
    assert!(catalog.automatic);
    assert_eq!(catalog.entries.len(), 1);
    assert!(!catalog.entries[0].contents);
    assert_eq!(catalog.entries[0].stats.entries, 4);
    run(Action::Delete(root.clone(), false));
    refresh(&dir).unwrap();
    assert!(load().unwrap().entries.is_empty());
    run(Action::Automatic(false));
    assert!(!read(&dir).unwrap().automatic);
    // The process for automatic updates gets its lock and has nothing to do.
    maintain(&dir).unwrap();

    // Without read access the outer folder cannot be rebuilt, but the inner one can.
    #[cfg(unix)]
    if !rustix::process::geteuid().is_root() {
        use std::os::unix::fs::PermissionsExt;
        let inner = root.join("inner");
        fs::create_dir(&inner).unwrap();
        run(Action::Build(root.clone(), false));
        run(Action::Build(inner.clone(), false));
        let access = |mode| fs::set_permissions(&root, fs::Permissions::from_mode(mode)).unwrap();
        access(0o300);
        let result = apply(Action::Exclude(inner.join("private")), &cancel);
        access(0o700);
        let reason = explain(&result.unwrap_err());
        assert!(reason.starts_with(&format!("Cannot list {}. ", root.display())));
        let entries = load().unwrap().entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].root, inner);
        run(Action::Delete(inner, false));
    }

    let guard = files::lock_file(&dir).unwrap();
    guard.lock().unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(50));
            cancel.store(true, Relaxed);
        });
        let result = apply(Action::Build(root, false), &cancel);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
    });
}
