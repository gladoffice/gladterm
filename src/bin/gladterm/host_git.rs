//! Git for a window on another computer. It names a question and never an argument,
//! and no question can change the repository.
use gladterm_control::{
    files::{GIT, Request, Said},
    git::{self, Answer, Failure, NULL_DEVICE, Repository, STATUS},
};
use rustix::process::fchdir;
use std::{
    ffi::OsString,
    io::{self, Read},
    os::{
        fd::{AsRawFd, BorrowedFd, OwnedFd},
        unix::process::CommandExt as _,
    },
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus},
    sync::mpsc::{Receiver, channel},
    thread,
    time::{Duration, Instant},
};

/// For all commands of one answer. The window waits twice as long.
const PATIENCE: Duration = Duration::from_secs(5);

// The desktop translates these.
const MISSING: &str = "Git is missing on this host.";
const LATE: &str = "Git timed out. Select a single file or try a smaller repository.";
const UNSUPPORTED: &str = "Use Git in the terminal for this repository.";

fn explain(failure: Failure) -> io::Error {
    io::Error::other(match failure {
        Failure::Late => LATE.into(),
        Failure::Missing(e) if e.kind() == io::ErrorKind::NotFound => MISSING.into(),
        Failure::Missing(e) => format!("Cannot start Git. {e}"),
        // The window shows one line.
        Failure::Git(words) => words.split_whitespace().collect::<Vec<_>>().join(" "),
        Failure::Other(text, args) => args
            .iter()
            .fold(text.to_owned(), |text, arg| text.replacen("{}", arg, 1)),
    })
}

/// Git starts in the open folder, even if another one has its path by now.
fn inside(folder: &OwnedFd) -> Command {
    let mut cmd = outside();
    let folder = folder.as_raw_fd();
    // SAFETY: only a system call that changes this child runs after fork, and the
    // folder stays open until the answer.
    unsafe {
        cmd.pre_exec(move || Ok(fchdir(BorrowedFd::borrow_raw(folder))?));
    }
    cmd
}

fn outside() -> Command {
    git::base(Path::new("/"), Path::new(NULL_DEVICE))
}

/// Collect the output until the deadline, and then end the process.
fn wait(
    child: &mut Child,
    out: &mut Vec<u8>,
    err: &mut Vec<u8>,
    deadline: Instant,
) -> io::Result<ExitStatus> {
    fn collect(mut pipe: impl Read + Send + 'static, limit: usize) -> Receiver<Vec<u8>> {
        let (send, receive) = channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = (&mut pipe).take(limit as u64).read_to_end(&mut bytes);
            let _ = send.send(bytes);
            // Many warnings must not stop it. Too much output ends it anyway.
            let _ = io::copy(&mut pipe, &mut io::sink());
        });
        receive
    }
    let output = collect(child.stdout.take().unwrap(), GIT + 1);
    let errors = collect(child.stderr.take().unwrap(), 4096);
    let left = || deadline.saturating_duration_since(Instant::now());
    let late = || io::Error::from(io::ErrorKind::TimedOut);
    let mut all = || {
        *out = output.recv_timeout(left()).map_err(|_| late())?;
        if out.len() > GIT {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        *err = errors.recv_timeout(left()).map_err(|_| late())?;
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            if left().is_zero() {
                return Err(late());
            }
            thread::sleep(Duration::from_millis(2));
        }
    };
    let result = all();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

/// The user's own ignore file as a setting, unless the repository names another.
/// Nothing else of the user's settings counts for automatic queries.
fn excludes(
    cmd: Command,
    run: impl FnOnce(&mut Command) -> Result<Answer, Failure>,
) -> Option<OsString> {
    let mut cmd = git::with_own_settings(cmd);
    cmd.args(["config", "-z", "--show-scope", "--path"]);
    cmd.args(["--get", "core.excludesFile"]);
    let (found, _) = run(&mut cmd).ok()?;
    let found = String::from_utf8(found).ok()?;
    let path = match found.split_once('\0') {
        Some(("system" | "global", path)) => PathBuf::from(path.trim_end_matches('\0')),
        Some(_) => return None,
        None => {
            let folder = |name| std::env::var_os(name).filter(|path| !path.is_empty());
            let config = folder("XDG_CONFIG_HOME").map(PathBuf::from);
            let config = config.or_else(|| Some(Path::new(&folder("HOME")?).join(".config")));
            config?.join("git/ignore")
        }
    };
    let mut setting = OsString::from("core.excludesFile=");
    setting.push(path);
    Some(setting)
}

/// `path` is where the folder was when it was opened.
pub(super) fn answer(
    folder: &OwnedFd,
    path: &Path,
    question: &Request,
) -> io::Result<(Said, Vec<u8>)> {
    let deadline = Instant::now() + PATIENCE;
    let run = |cmd: &mut Command, differ| {
        git::run(cmd, differ, GIT, |child, out, err| {
            wait(child, out, err, deadline)
        })
    };
    let command = || git::automatic(inside(folder), outside, |cmd| run(cmd, true));
    let once = |cmd: &mut Command| run(cmd, false);
    let repository = Repository {
        root: path,
        resolve: |path| path.canonicalize(),
        command: &command,
        run: &once,
    };
    let (prefix, _) = once(command().args(["rev-parse", "--is-inside-work-tree", "--show-prefix"]))
        .map_err(explain)?;
    let prefix = String::from_utf8_lossy(&prefix).into_owned();
    // The settings of a repository can name any other folder as its files.
    let prefix = prefix
        .strip_prefix("true\n")
        .ok_or_else(|| io::Error::other(UNSUPPORTED))?;
    let prefix = prefix.strip_suffix('\n').unwrap_or(prefix).to_owned();
    // Nothing above the folder. At the top, even "." would hide some commits.
    let scope = (!prefix.is_empty()).then_some(Path::new("."));
    let (bytes, truncated) = match question {
        Request::GitStatus => repository.check_filters().and_then(|()| {
            let setting = excludes(inside(folder), |cmd| run(cmd, true));
            let mut cmd = command();
            if let Some(setting) = setting {
                cmd.arg("-c").arg(setting);
            }
            once(cmd.args(STATUS).arg("--").args(scope))
        }),
        Request::GitHistory { skip } => repository.history(scope, *skip),
        Request::GitChange { path } => repository.changes(Some(Path::new(path))),
        Request::GitCommit { id } => repository.commit(scope, id),
        _ => unreachable!("a question about files"),
    }
    .map_err(explain)?;
    let said = Said {
        size: bytes.len() as u64,
        truncated,
        prefix,
    };
    Ok((said, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::BTreeMap,
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    fn git(folder: &Path, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(folder)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
            .args(["-c", "user.name=A", "-c", "user.email=a@example.org"])
            // Otherwise a commit leaves a process that works in the repository.
            .args(["-c", "maintenance.auto=false"])
            .args(args)
            .status();
        assert!(status.unwrap().success(), "{args:?}");
    }

    fn ask(folder: &Path, question: Request) -> Result<(Said, String), String> {
        let open = OwnedFd::from(fs::File::open(folder).unwrap());
        answer(&open, folder, &question)
            .map(|(said, bytes)| (said, String::from_utf8(bytes).unwrap()))
            .map_err(|e| e.to_string())
    }

    fn change(path: &str) -> Request {
        Request::GitChange { path: path.into() }
    }

    fn head(folder: &Path) -> String {
        let (_, log) = ask(folder, Request::GitHistory { skip: 0 }).unwrap();
        log.split('\0').next().unwrap().into()
    }

    /// A commit, one changed and one new file.
    fn repository() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("project");
        fs::create_dir_all(root.join("sub")).unwrap();
        git(&root, &["init", "-qb", "main"]);
        for name in ["file", "same", "sub/inner"] {
            fs::write(root.join(name), "old\n").unwrap();
        }
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "-qm", "first"]);
        for name in ["file", "sub/inner", "new"] {
            fs::write(root.join(name), "changed\n").unwrap();
        }
        (dir, root)
    }

    fn all(folder: &Path, out: &mut BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                all(&path, out);
            } else {
                let time = path.metadata().unwrap().modified().unwrap();
                out.insert(path.clone(), (fs::read(&path).unwrap(), time));
            }
        }
    }

    #[test]
    fn answers_leave_the_repository_as_it_is() {
        let (_dir, root) = repository();
        // The index has another time for this one, which Git likes to correct.
        fs::write(root.join("same"), "old\n").unwrap();
        let files = || {
            let mut files = BTreeMap::new();
            all(&root, &mut files);
            files
        };
        let before = files();
        let (said, status) = ask(&root, Request::GitStatus).unwrap();
        assert_eq!((said.prefix.as_str(), said.truncated), ("", false));
        assert!(status.contains("\0? new\0") && status.contains(" file\0"));
        assert!(!status.contains(" same\0"));
        assert!(files() == before);
        let (_, patch) = ask(&root, change("file")).unwrap();
        assert!(patch.contains("\n-old\n+changed\n") && !patch.contains("inner"));
        let (_, patch) = ask(&root, change("same")).unwrap();
        assert_eq!(patch, "");
        let id = head(&root);
        let (_, commit) = ask(&root, Request::GitCommit { id }).unwrap();
        assert!(commit.contains("first") && commit.contains("\n+old\n"));
        let mut after = files();
        // A diff can still correct the times in the index.
        let index = root.join(".git/index");
        after.insert(index.clone(), before[&index].clone());
        let changed = |path: &&PathBuf| before.get(*path) != after.get(*path);
        let paths = before.keys().chain(after.keys()).filter(changed);
        assert_eq!(paths.collect::<Vec<_>>(), Vec::<&PathBuf>::new());
    }

    #[test]
    fn a_hostile_repository_runs_nothing() {
        let (dir, root) = repository();
        let ran = dir.path().join("ran");
        let script = dir.path().join("script");
        fs::write(&script, format!("#!/bin/sh\necho x >> {}\n", ran.display())).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let run = script.to_str().unwrap();
        let hooks = dir.path().join("hooks");
        fs::create_dir(&hooks).unwrap();
        for hook in ["post-index-change", "reference-transaction"] {
            symlink(&script, hooks.join(hook)).unwrap();
        }
        fs::write(root.join(".gitattributes"), "* diff=evil\n").unwrap();
        git(&root, &["add", ".gitattributes"]);
        git(&root, &["commit", "-qm", "attributes"]);
        for (key, value) in [
            ("core.hooksPath", hooks.to_str().unwrap()),
            ("core.fsmonitor", run),
            ("core.pager", run),
            ("pager.log", run),
            ("pager.diff", run),
            ("diff.external", run),
            ("diff.evil.command", run),
            ("diff.evil.textconv", run),
            ("gpg.program", run),
            ("log.showSignature", "true"),
            ("core.sshCommand", run),
            ("remote.far.url", "ssh://far/x"),
            ("remote.far.promisor", "true"),
            ("remote.far.uploadpack", run),
            ("extensions.partialClone", "far"),
            ("core.repositoryFormatVersion", "1"),
            ("alias.status", run),
        ] {
            git(&root, &["config", key, value]);
        }
        // Prove that the traps work.
        let plain = Command::new("git").current_dir(&root).arg("diff").output();
        plain.unwrap();
        assert!(ran.exists());
        fs::remove_file(&ran).unwrap();
        ask(&root, Request::GitStatus).unwrap();
        ask(&root, change("file")).unwrap();
        let id = head(&root);
        ask(&root, Request::GitCommit { id: id.clone() }).unwrap();
        // A missing object is not fetched.
        let blob = root.join(".git/objects/33/67afdbbf91e638efe983616377c60477cc6612");
        assert!(blob.is_file(), "the object of a file with the text old");
        fs::remove_file(blob).unwrap();
        ask(&root, change("file")).unwrap_err();
        assert!(!ran.exists());
        for (key, text) in [
            ("hook.evil.command", UNSUPPORTED),
            ("filter.evil.clean", "clean filter"),
            ("filter.evil.process", "clean filter"),
        ] {
            git(&root, &["config", key, run]);
            for question in [Request::GitStatus, change("file")] {
                let error = ask(&root, question).unwrap_err();
                assert!(error.contains(text), "{key}: {error}");
            }
            git(&root, &["config", "--unset", key]);
        }
        assert!(!ran.exists());
    }

    #[test]
    fn nothing_outside_the_folder_is_shown() {
        let (dir, root) = repository();
        let (said, status) = ask(&root.join("sub"), Request::GitStatus).unwrap();
        assert_eq!(said.prefix, "sub/");
        assert!(status.contains(" sub/inner\0") && !status.contains("file"));
        let id = head(&root);
        let (_, commit) = ask(&root.join("sub"), Request::GitCommit { id }).unwrap();
        assert!(commit.contains("b/inner") && !commit.contains("b/file"));
        // A link took the place of a folder.
        let outside = dir.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("inner"), "secret\n").unwrap();
        fs::rename(root.join("sub"), root.join("moved")).unwrap();
        symlink(&outside, root.join("sub")).unwrap();
        let (_, patch) = ask(&root, change("sub/inner")).unwrap();
        assert!(patch.contains("\n-old\n") && !patch.contains("secret"));
        // The repository names other folders as its own.
        git(
            &root,
            &["config", "core.worktree", outside.to_str().unwrap()],
        );
        for question in [Request::GitStatus, change("inner")] {
            assert_eq!(ask(&root, question).unwrap_err(), UNSUPPORTED);
        }
        let above = dir.path().to_str().unwrap();
        git(&root, &["config", "core.worktree", above]);
        let (said, status) = ask(&root, Request::GitStatus).unwrap();
        assert_eq!(said.prefix, "project/");
        assert!(!status.contains("outside"));
    }

    #[test]
    fn only_a_question_reaches_git() {
        let (_dir, root) = repository();
        for id in ["HEAD", "main", "--output=x", "", "HEAD:file"] {
            let id = id.into();
            let error = ask(&root, Request::GitCommit { id }).unwrap_err();
            assert_eq!(error, "Select a commit from Git history.");
        }
        // Paths have no magic.
        let (_, patch) = ask(&root, change(":(glob)**")).unwrap();
        assert_eq!(patch, "");
        let (_, patch) = ask(&root, change("--cached")).unwrap();
        assert_eq!(patch, "");
    }

    #[test]
    fn a_folder_without_a_repository_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let error = ask(dir.path(), Request::GitStatus).unwrap_err();
        assert!(error.contains("not in a Git repository"), "{error}");
        git(dir.path(), &["init", "-q"]);
        let (_, log) = ask(dir.path(), Request::GitHistory { skip: 0 }).unwrap();
        assert_eq!(log, "");
        fs::write(dir.path().join("first"), "text\n").unwrap();
        git(dir.path(), &["add", "first"]);
        let (_, patch) = ask(dir.path(), change("first")).unwrap();
        assert!(patch.contains("\n+text\n"));
    }

    #[test]
    fn a_folder_keeps_its_repository_after_a_move() {
        let (dir, root) = repository();
        let open = OwnedFd::from(fs::File::open(&root).unwrap());
        fs::rename(&root, dir.path().join("moved")).unwrap();
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-q"]);
        let (_, status) = answer(&open, &root, &Request::GitStatus).unwrap();
        assert!(String::from_utf8(status).unwrap().contains("? new\0"));
    }

    #[test]
    fn output_and_time_have_limits() {
        let start = |script: &str| {
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", script])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            cmd
        };
        let run = |script: &str, time| {
            let deadline = Instant::now() + Duration::from_millis(time);
            git::run(&mut start(script), false, GIT, |child, out, err| {
                wait(child, out, err, deadline)
            })
        };
        assert!(matches!(run("exec sleep 60", 100), Err(Failure::Late)));
        assert!(matches!(
            run("exec sleep 60 >&- 2>&-", 100),
            Err(Failure::Late)
        ));
        let (bytes, truncated) = run("exec yes", 30_000).unwrap();
        assert_eq!((bytes.len(), truncated), (GIT, true));
        // Endless warnings do not fill the pipe.
        let noise = "head -c 500000 /dev/zero >&2; echo done";
        assert_eq!(run(noise, 30_000).unwrap(), (b"done\n".to_vec(), false));
        let missing = git::run(
            &mut Command::new("/nowhere"),
            false,
            1,
            |_, _, _| unreachable!(),
        );
        assert_eq!(explain(missing.unwrap_err()).to_string(), MISSING);
    }
}
