use super::super::tests::Window;
use super::*;
use gladterm_control::files::PART;
use serde_json::{Value, json};
use std::{
    fs::{self, Permissions},
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
};

const OLD: &str = "the old text\r\n";
const NEW: &str = "the new text\r\n";

fn version(path: &Path) -> Value {
    let found = fs::metadata(path).unwrap();
    let hash = Sha256::digest(fs::read(path).unwrap());
    let digits = hash.iter().map(|byte| format!("{byte:02x}"));
    json!({"id": [found.dev(), found.ino()], "sha256": digits.collect::<String>()})
}

fn put(window: &mut Window, part: &[u8]) -> Value {
    window.send(json!({"op":"put", "bytes":part.len()}), part);
    window.reply()
}

fn write(window: &mut Window, name: &str, expected: &Value, size: usize) -> Value {
    window.ask(json!({"op":"write", "path":name, "expected":expected, "size":size}))
}

/// A window with one file in its project, and what that file is.
fn file() -> (Window, PathBuf, Value) {
    let window = Window::new();
    let path = window.project().join("file");
    fs::write(&path, OLD).unwrap();
    let expected = version(&path);
    (window, path, expected)
}

fn names(window: &Window) -> Vec<String> {
    let entries = fs::read_dir(window.project()).unwrap();
    let mut names: Vec<_> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_read_says_which_version_a_save_replaces() {
    let (mut window, path, expected) = file();
    fs::set_permissions(&path, Permissions::from_mode(0o751)).unwrap();
    let read = json!({"op":"read", "path":"file", "most":99});
    let found = window.ask(read.clone());
    assert_eq!(found["id"], expected["id"]);
    assert_eq!(write(&mut window, "file", &expected, NEW.len()), "more");
    let (start, end) = NEW.split_at(4);
    assert_eq!(put(&mut window, start.as_bytes()), "more");
    assert_eq!(fs::read_to_string(&path).unwrap(), OLD);
    assert_eq!(names(&window), ["file"]);
    let saved = put(&mut window, end.as_bytes());
    assert_eq!(fs::read_to_string(&path).unwrap(), NEW);
    assert_eq!(saved["saved"], version(&path)["id"]);
    assert_eq!(saved["saved"], window.ask(read)["id"]);
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o7777, 0o751);
    assert_eq!(names(&window), ["file"]);
    // The same request again does not save again.
    assert_eq!(write(&mut window, "file", &expected, NEW.len()), "changed");
    window.refused(json!({"op":"put", "bytes":0}));
}

#[test]
fn a_text_can_become_empty_or_large() {
    let (mut window, path, expected) = file();
    assert_eq!(write(&mut window, "file", &expected, 0), "more");
    assert!(put(&mut window, b"")["saved"].is_array());
    assert_eq!(fs::read(&path).unwrap(), b"");
    let long = "é\n".repeat(TEXT / 3);
    let expected = version(&path);
    assert_eq!(write(&mut window, "file", &expected, long.len()), "more");
    let mut parts = long.as_bytes().chunks(PART).peekable();
    while let Some(part) = parts.next() {
        let reply = put(&mut window, part);
        assert_eq!(reply == "more", parts.peek().is_some());
    }
    assert!(fs::read_to_string(&path).unwrap() == long);
    let over = write(&mut window, "file", &version(&path), TEXT + 1);
    assert!(over["error"].as_str().unwrap().contains("4 MiB"));
}

/// Each change comes before the request, and between it and the last part.
#[test]
fn a_changed_file_stays_as_it_is() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 4] = [
        ("other text", |path| {
            fs::write(path, "the 0ld text\r\n").unwrap()
        }),
        ("longer", |path| {
            fs::write(path, format!("{OLD}more")).unwrap()
        }),
        ("empty", |path| fs::write(path, "").unwrap()),
        ("another file", |path| {
            let new = path.with_file_name("new");
            fs::write(&new, OLD).unwrap();
            fs::rename(new, path).unwrap();
        }),
    ];
    for (what, change) in changes {
        for early in [true, false] {
            let (mut window, path, expected) = file();
            if early {
                change(&path);
            }
            let reply = write(&mut window, "file", &expected, NEW.len());
            if early {
                assert_eq!(reply, "changed", "{what}");
            } else {
                assert_eq!(reply, "more", "{what}");
                change(&path);
            }
            let now = version(&path);
            if !early {
                assert_eq!(put(&mut window, NEW.as_bytes()), "changed", "{what}");
            }
            assert_eq!(version(&path), now, "{what}");
            assert_eq!(names(&window), ["file"], "{what}");
            // Nothing is left to finish.
            window.refused(json!({"op":"put", "bytes":0}));
        }
    }
}

#[test]
fn nothing_else_takes_the_place_of_the_file() {
    let outside = tempfile::tempdir().unwrap();
    let other = outside.path().join("file");
    fs::write(&other, OLD).unwrap();
    // A link to another file with the same text, for the file or its folder.
    let (mut window, path, _) = file();
    let folder = window.project().join("folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("file"), OLD).unwrap();
    for (name, target) in [("file", path), ("folder/file", folder)] {
        let inside = window.project().join(name);
        let expected = version(&inside);
        assert_eq!(write(&mut window, name, &expected, NEW.len()), "more");
        fs::rename(&target, window.1.path().join("moved")).unwrap();
        let gone = window.refused_put(NEW.as_bytes());
        assert!(gone.contains("moved or deleted"), "{gone}");
        fs::rename(window.1.path().join("moved"), &target).unwrap();

        assert_eq!(write(&mut window, name, &expected, NEW.len()), "more");
        fs::rename(&target, window.1.path().join("moved")).unwrap();
        let to = if name == "file" {
            &*other
        } else {
            outside.path()
        };
        symlink(to, &target).unwrap();
        assert!(window.refused_put(NEW.as_bytes()).contains("Links"));
        assert_eq!(fs::read_to_string(&other).unwrap(), OLD);
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
        fs::remove_file(&target).unwrap();
        fs::rename(window.1.path().join("moved"), &target).unwrap();
        assert_eq!(fs::read_to_string(&inside).unwrap(), OLD);
    }
    for path in ["", "/etc/passwd", "../project/file", "nowhere"] {
        let expected = version(&other);
        assert!(write(&mut window, path, &expected, 1)["error"].is_string());
    }
    assert_eq!(names(&window), ["file", "folder"]);
}

#[test]
fn a_file_that_a_save_would_change_otherwise_is_only_for_reading() {
    let refused = |prepare: fn(&Path)| {
        let (mut window, path, _) = file();
        let read = json!({"op":"read", "path":"file", "most":99});
        assert!(window.ask(read.clone())["id"].is_array());
        // Between the parts, so that only the last check can find it.
        let expected = version(&path);
        assert_eq!(write(&mut window, "file", &expected, NEW.len()), "more");
        prepare(&path);
        let error = window.refused_put(NEW.as_bytes());
        assert_eq!(fs::read_to_string(&path).unwrap(), OLD);
        let left = names(&window);
        assert!(
            left.iter()
                .all(|name| ["file", "two"].contains(&name.as_str()))
        );
        (error, window.ask(read)["id"].is_null())
    };
    let link = |path: &Path| fs::hard_link(path, path.with_file_name("two")).unwrap();
    assert_eq!(refused(link), (OWN.into(), true));
    let mode: [fn(&Path); 2] = [
        |path| fs::set_permissions(path, Permissions::from_mode(0o444)).unwrap(),
        |path| fs::set_permissions(path, Permissions::from_mode(0o4755)).unwrap(),
    ];
    for prepare in mode {
        assert_eq!(refused(prepare), (OWN.into(), true));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn attributes_are_kept_or_the_save_is_refused() {
    let (mut window, path, _) = file();
    let flags = rustix::fs::XattrFlags::empty();
    if rustix::fs::setxattr(&path, c"user.review", b"kept", flags).is_err() {
        return; // This file system has none.
    }
    let expected = version(&path);
    assert_eq!(write(&mut window, "file", &expected, NEW.len()), "more");
    assert_eq!(window.refused_put(NEW.as_bytes()), ATTRIBUTES);
    assert_eq!(fs::read_to_string(&path).unwrap(), OLD);
    assert_eq!(names(&window), ["file"]);
}

#[test]
fn two_windows_do_not_save_at_the_same_time() {
    let (mut window, path, expected) = file();
    let other = File::open(&path).unwrap();
    other.lock().unwrap();
    let busy = write(&mut window, "file", &expected, NEW.len());
    assert_eq!(busy["error"], BUSY);
    assert_eq!(fs::read_to_string(&path).unwrap(), OLD);
    assert_eq!(names(&window), ["file"]);
    other.unlock().unwrap();
    assert_eq!(write(&mut window, "file", &expected, NEW.len()), "more");
    assert!(put(&mut window, NEW.as_bytes())["saved"].is_array());
}

/// A window that lost the answer must not hear of the old text while the new one
/// can still come.
#[test]
fn a_check_waits_until_the_save_is_over() {
    let (mut window, path, expected) = file();
    let settled = || settled(&File::open(&path).unwrap()).map_err(|error| error.to_string());
    let read = json!({"op":"read", "path":"file", "most":99});
    let check = json!({"op":"read", "path":"file", "most":99, "settled":true});
    assert_eq!(window.ask(check.clone())["id"], expected["id"]);
    assert_eq!(write(&mut window, "file", &expected, NEW.len()), "more");
    assert_eq!(window.refused(check.clone()), BUSY);
    assert_eq!(window.ask(read)["id"], expected["id"]);
    assert_eq!(put(&mut window, &NEW.as_bytes()[..3]), "more");
    assert_eq!(settled(), Err(BUSY.into()));
    let saved = put(&mut window, &NEW.as_bytes()[3..]);
    assert_eq!(window.ask(check.clone())["id"], saved["saved"]);
    // A save that fails is over as well.
    let expected = version(&path);
    assert_eq!(write(&mut window, "file", &expected, 1), "more");
    window.refused_put(b"");
    assert_eq!(window.ask(check)["id"], expected["id"]);
}

/// The same path can lead to another project by the end of the text.
#[test]
fn a_moved_project_gets_no_text() {
    for copy in [false, true] {
        let (mut window, path, expected) = file();
        assert_eq!(write(&mut window, "file", &expected, NEW.len()), "more");
        let moved = window.1.path().join("moved");
        fs::rename(window.project(), &moved).unwrap();
        if copy {
            fs::create_dir(window.project()).unwrap();
            fs::write(&path, OLD).unwrap();
        }
        assert_eq!(put(&mut window, NEW.as_bytes()), "changed");
        assert_eq!(fs::read_to_string(moved.join("file")).unwrap(), OLD);
        assert_eq!(fs::read_dir(moved).unwrap().count(), 1);
        assert!(!copy || fs::read_to_string(&path).unwrap() == OLD);
    }
}

/// The last look before the rename, after the contents were compared.
#[test]
fn the_last_look_finds_every_change() {
    let (window, _, _) = file();
    let project = window.project().canonicalize().unwrap();
    let parent = project.join("folder");
    let path = parent.join("file");
    let root = Root {
        folder: super::super::root(project.to_str().unwrap()).unwrap(),
        path: project.to_str().unwrap().into(),
    };
    let changes: [(&str, &dyn Fn()); 5] = [
        ("the same size and time", &|| {
            let time = fs::metadata(&path).unwrap().modified().unwrap();
            let mut file = File::options().write(true).open(&path).unwrap();
            file.write_all(b"THE").unwrap();
            file.set_modified(time).unwrap();
        }),
        ("permissions", &|| {
            fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap()
        }),
        ("a second name", &|| {
            fs::hard_link(&path, project.join("two")).unwrap()
        }),
        ("another folder", &|| {
            fs::rename(&parent, project.join("moved")).unwrap();
            fs::create_dir(&parent).unwrap();
            fs::rename(project.join("moved/file"), &path).unwrap();
        }),
        ("no folder", &|| fs::remove_dir_all(&parent).unwrap()),
    ];
    for (what, change) in changes {
        let _ = fs::create_dir(&parent);
        fs::write(&path, OLD).unwrap();
        // The clock of a file system moves in steps of a few milliseconds.
        std::thread::sleep(std::time::Duration::from_millis(30));
        let (folder, _, _, before) = target(&root, "folder/file").unwrap();
        let look = || in_place(&root, "folder/file", &folder, &before);
        assert!(look().unwrap(), "{what}");
        change();
        assert!(!look().unwrap_or(false), "{what}");
    }
    let found = || target(&root, "file").unwrap().3;
    let (before, mut group) = (found(), found());
    group.st_gid += 1;
    assert!(untouched(&before, &before) && !untouched(&before, &group));
}

#[test]
fn a_folder_that_takes_no_file_keeps_the_old_one() {
    let (mut window, path, expected) = file();
    assert_eq!(write(&mut window, "file", &expected, NEW.len()), "more");
    let mode = |mode| fs::set_permissions(path.parent().unwrap(), Permissions::from_mode(mode));
    mode(0o555).unwrap();
    let reply = put(&mut window, NEW.as_bytes());
    mode(0o755).unwrap();
    // Root may do it all the same.
    if reply["saved"].is_null() {
        assert!(reply["error"].is_string());
        assert_eq!(version(&path), expected);
    }
    assert_eq!(names(&window), ["file"]);
}

#[test]
fn parts_that_do_not_fit_save_nothing() {
    let (mut window, path, expected) = file();
    for part in [&b""[..], b"too long"] {
        assert_eq!(write(&mut window, "file", &expected, 3), "more");
        window.refused_put(part);
        window.refused(json!({"op":"put", "bytes":0}));
    }
    // A new request forgets the parts of the one before.
    assert_eq!(write(&mut window, "file", &expected, 3), "more");
    assert_eq!(put(&mut window, b"ab"), "more");
    assert_eq!(write(&mut window, "file", &expected, 3), "more");
    assert_eq!(put(&mut window, b"xy"), "more");
    assert!(put(&mut window, b"z")["saved"].is_array());
    assert_eq!(fs::read_to_string(&path).unwrap(), "xyz");
}

#[test]
fn a_staged_file_goes_with_its_guard() {
    let (window, path, _) = file();
    let folder: OwnedFd = File::open(window.project()).unwrap().into();
    let mut staged = Staged::new(&folder).unwrap();
    staged.file.write_all(b"half").unwrap();
    assert_eq!(names(&window).len(), 2);
    drop(staged);
    assert_eq!(names(&window), ["file"]);
    // Also if the rename fails.
    let staged = Staged::new(&folder).unwrap();
    assert!(staged.replace("nowhere/file").is_err());
    assert_eq!(names(&window), ["file"]);
    assert_eq!(fs::read_to_string(path).unwrap(), OLD);
}

/// Some programs change each new file in a folder.
#[test]
fn only_our_own_complete_file_takes_the_place() {
    let (window, _, _) = file();
    let project = window.project();
    let folder: OwnedFd = File::open(&project).unwrap().into();
    let other = project.join("other");
    type Change<'a> = &'a dyn Fn(&std::path::Path);
    let changes: [(&str, bool, Change); 5] = [
        ("another file", false, &|new| {
            fs::write(&other, NEW).unwrap();
            fs::set_permissions(&other, Permissions::from_mode(0o600)).unwrap();
            fs::rename(&other, new).unwrap();
        }),
        ("a link to it", false, &|new| {
            fs::rename(new, &other).unwrap();
            std::os::unix::fs::symlink(&other, new).unwrap();
        }),
        ("no file", true, &|new| fs::remove_file(new).unwrap()),
        ("another size", true, &|new| fs::write(new, "x").unwrap()),
        ("permissions", true, &|new| {
            fs::set_permissions(new, Permissions::from_mode(0o644)).unwrap()
        }),
    ];
    for (what, gone, change) in changes {
        let mut staged = Staged::new(&folder).unwrap();
        staged.file.write_all(NEW.as_bytes()).unwrap();
        let before = fstat(&staged.file).unwrap();
        let new = project.join(staged.name.as_ref().unwrap());
        assert!(staged.is_ready(NEW.len(), &before), "{what}");
        change(&new);
        assert!(!staged.is_ready(NEW.len(), &before), "{what}");
        drop(staged);
        // What is not ours stays.
        assert_eq!(new.symlink_metadata().is_err(), gone, "{what}");
    }
}

/// A lock that all saves share says nothing about the file.
#[test]
fn a_shared_lock_that_stays_busy_is_no_change() {
    let late = TryLockError::Error(io::ErrorKind::TimedOut.into());
    assert_eq!(busy(late).to_string(), BUSY);
    assert_eq!(busy(TryLockError::WouldBlock).to_string(), BUSY);
    let other = busy(TryLockError::Error(io::ErrorKind::PermissionDenied.into()));
    assert_eq!(other.kind(), io::ErrorKind::PermissionDenied);
}
