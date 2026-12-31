//! Profile-wide index preferences and maintenance. Only existing snapshots are
//! eligible for automatic refresh. An explicit build is the only way to opt in
//! a new location or start collecting content fingerprints.
use super::{Stats, cancelled_or_continue, content, files};
use crate::{
    i18n::{msg, tr},
    platform::{
        disks,
        files::{Inspect, MetadataExt},
        process,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, TryLockError},
    io,
    path::{Component, Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub root: PathBuf,
    pub contents: bool,
    pub stats: Stats,
}

#[derive(Clone, Debug)]
pub(crate) struct Catalog {
    pub entries: Vec<Entry>,
    pub disks: Vec<PathBuf>,
    pub excluded: Vec<PathBuf>,
    pub automatic: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    Build(PathBuf, bool),
    Delete(PathBuf, bool),
    Automatic(bool),
    Exclude(PathBuf),
    Include(PathBuf),
}

#[derive(Default, Deserialize, Serialize)]
struct Policy {
    automatic: bool,
    excluded: Vec<PathBuf>,
}

fn directory() -> io::Result<PathBuf> {
    Ok(files::state_dir()?.join("index-manager"))
}

fn read(dir: &Path) -> io::Result<Policy> {
    if !dir.try_exists()? {
        return Ok(Policy::default());
    }
    if !files::private_dir(dir) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let file = match files::open_no_follow(&dir.join("policy.json")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Policy::default()),
        result => result?,
    };
    let meta = file.info()?;
    if !meta.is_file() || meta.mode() & 0o077 != 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let rules: Policy = serde_json::from_reader(io::BufReader::new(file))?;
    if rules
        .excluded
        .iter()
        .any(|path| !path.is_absolute() || path.components().any(|c| c == Component::ParentDir))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(rules)
}

fn save(dir: &Path, rules: &Policy) -> io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, rules)?;
    files::sync(tmp.as_file())?;
    files::publish(tmp, &dir.join("policy.json"))?;
    Ok(())
}

pub(crate) fn excluded() -> io::Result<Vec<PathBuf>> {
    Ok(read(&directory()?)?.excluded)
}

pub(crate) fn load() -> io::Result<Catalog> {
    let rules = read(&directory()?)?;
    let entries = super::list()?
        .into_iter()
        .map(|(root, contents, stats)| Entry {
            root,
            contents,
            stats,
        })
        .collect();
    Ok(Catalog {
        entries,
        disks: disks::local(super::sensitive)?,
        excluded: rules.excluded,
        automatic: rules.automatic,
    })
}

fn normalize(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // A future exclusion may be beneath an existing symlink. Resolve that
    // parent now, before the folder exists and can be indexed.
    for ancestor in path.ancestors() {
        match files::canonicalize(ancestor) {
            Ok(parent) => {
                let rest = path.strip_prefix(ancestor).unwrap();
                if rest.components().any(|c| c == Component::ParentDir) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                return Ok(if rest.as_os_str().is_empty() {
                    parent
                } else {
                    parent.join(rest)
                });
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

fn build(root: &Path, contents: bool, rules: &Policy, cancel: &AtomicBool) -> io::Result<()> {
    if let Some(path) = rules.excluded.iter().find(|path| root.starts_with(path)) {
        return Err(io::Error::other(msg(
            "{} is excluded. Remove it from Excluded folders first.",
            &[&path.display()],
        )));
    }
    if super::sensitive(root) {
        return Err(io::Error::other(tr(
            "GladTerm does not index private or system folders.",
        )));
    }
    fs::read_dir(root)
        .map_err(|e| io::Error::other(msg("Cannot list {}. {}", &[&root.display(), &e])))?;
    if contents {
        content::build_excluding(root, &rules.excluded, cancel)?;
    } else {
        super::build_excluding(root, &rules.excluded, cancel)?;
    }
    Ok(())
}

/// A failure as the user reads it. A refusal is `Other` and says itself what
/// to do. The system only names the problem.
pub(crate) fn explain(error: &io::Error) -> String {
    use io::ErrorKind::{InvalidInput, NotADirectory, NotFound, Other};
    let advice = match error.kind() {
        Other => return error.to_string(),
        InvalidInput | NotFound | NotADirectory => tr("Enter a local folder path."),
        _ => tr("Check your state directory permissions and available space."),
    };
    format!("{advice} {error}")
}

fn delete(root: &Path, contents: bool) -> io::Result<()> {
    if contents {
        content::remove(root)
    } else {
        super::remove(root)
    }
}

fn change(
    dir: &Path,
    mut rules: Policy,
    path: PathBuf,
    exclude: bool,
    cancel: &AtomicBool,
) -> io::Result<()> {
    let path = if !exclude && rules.excluded.contains(&path) {
        path
    } else {
        normalize(&path)?
    };
    if exclude == rules.excluded.contains(&path) {
        return Ok(());
    }
    if exclude {
        rules.excluded.push(path.clone());
        rules.excluded.sort_unstable();
    } else {
        rules.excluded.retain(|p| *p != path);
    }
    // Remove affected snapshots before publishing a stricter policy. If the
    // rebuild fails or is canceled, live search replaces the missing index.
    let mut rebuild = Vec::new();
    let entries = super::list()?;
    cancelled_or_continue(cancel)?;
    for (root, contents, _) in entries {
        if path.starts_with(&root) || root.starts_with(&path) {
            delete(&root, contents)?;
            if !rules.excluded.iter().any(|p| root.starts_with(p)) {
                rebuild.push((root, contents));
            }
        }
    }
    save(dir, &rules)?;
    // One folder that cannot be rebuilt must not cost the others their index.
    let mut result = Ok(());
    for (root, contents) in rebuild {
        cancelled_or_continue(cancel)?;
        result = result.and(build(&root, contents, &rules, cancel));
    }
    result
}

// The foreground takes priority over an automatic pass. The directory lock
// also serializes policy changes with builds in other GladTerm processes.
static INTERRUPT: AtomicBool = AtomicBool::new(false);
static WORKER: Mutex<Option<thread::Thread>> = Mutex::new(None);

pub(crate) fn apply(action: Action, cancelled: &AtomicBool) -> io::Result<Catalog> {
    cancelled_or_continue(cancelled)?;
    let dir = directory()?;
    files::create_private_dir(&dir)?;
    if !files::private_dir(&dir) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let guard = files::lock_file(&dir)?;
    loop {
        cancelled_or_continue(cancelled)?;
        INTERRUPT.store(true, Relaxed);
        match guard.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(40)),
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
    let mut rules = read(&dir)?;
    match action {
        Action::Build(path, contents) => {
            if path.symlink_metadata()?.is_symlink() {
                return Err(io::Error::other(tr(
                    "Choose the folder itself, not a link to it.",
                )));
            }
            build(&normalize(&path)?, contents, &rules, cancelled)?;
        }
        Action::Delete(path, contents) => delete(&path, contents)?,
        Action::Automatic(enabled) => {
            rules.automatic = enabled;
            save(&dir, &rules)?;
            if enabled {
                start();
            } else if let Some(worker) = WORKER.lock().unwrap().as_ref() {
                worker.unpark();
            }
        }
        Action::Exclude(path) => change(&dir, rules, path, true, cancelled)?,
        Action::Include(path) => change(&dir, rules, path, false, cancelled)?,
    }
    load()
}

fn refresh(dir: &Path) -> io::Result<()> {
    let guard = files::lock_file(dir)?;
    guard.try_lock()?;
    INTERRUPT.store(false, Relaxed);
    let rules = read(dir)?;
    if !rules.automatic {
        return Ok(());
    }
    for (root, contents, _) in super::list()? {
        cancelled_or_continue(&INTERRUPT)?;
        if rules.excluded.iter().any(|path| root.starts_with(path)) {
            continue;
        }
        // Unavailable media and busy snapshots must not block other indexes.
        let _ = if contents {
            content::refresh(&root, &rules.excluded, &INTERRUPT)
        } else {
            super::refresh(&root, &rules.excluded, &INTERRUPT)
        };
    }
    Ok(())
}

fn maintain(dir: &Path) -> io::Result<()> {
    // A second process can take over when the first closes. Waiting for the
    // lock consumes no CPU, and process exit releases it automatically.
    let mut options = File::options();
    gladterm_control::file::private(options.read(true).create(true).append(true));
    let leader = gladterm_control::file::no_follow(&mut options).open(dir.join("worker.lock"))?;
    leader.lock()?;
    let mut delay = Duration::from_secs(30);
    while read(dir)?.automatic {
        thread::park_timeout(delay);
        let _ = refresh(dir);
        delay = Duration::from_secs(300);
    }
    Ok(())
}

pub(crate) fn start() {
    // No directory creation, disk discovery or snapshot scan at startup.
    let _ = thread::Builder::new()
        .name("index-refresh".into())
        .spawn(|| {
            process::lower_priority();
            let Ok(dir) = directory() else { return };
            {
                let mut slot = WORKER.lock().unwrap();
                if slot.is_some() || !read(&dir).is_ok_and(|rules| rules.automatic) {
                    return;
                }
                *slot = Some(thread::current());
            }
            let _ = maintain(&dir);
            *WORKER.lock().unwrap() = None;
        });
}

#[cfg(test)]
mod tests;
