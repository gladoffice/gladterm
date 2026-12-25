//! What a project belongs to: the repository of a worktree, or the one around
//! an inner repository. Names of folders and a small `.git` file tell it, so
//! this starts no Git and opens nothing that the file points to.
use super::super::{Views, filename, files_views, git_views, msg};
use crate::platform::files;
use gpui::{App, Task, prelude::*};
use std::{
    collections::{HashMap, VecDeque},
    io::Read,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

/// No path in a `.git` file is longer.
const LINK: u64 = 4096;
const NAME: usize = 60;
/// Opening the list again in this time reads nothing.
const FRESH: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Origin {
    Worktree(String),
    Inside(String),
}

/// One worker reads the folders one after the other. A folder that does not
/// answer holds up a single thread, and never the interface.
#[derive(Default)]
struct Origins {
    known: HashMap<PathBuf, (Instant, Option<Origin>)>,
    queue: VecDeque<PathBuf>,
    worker: Option<Task<()>>,
}
impl gpui::Global for Origins {}

/// "worktree of shop" or "inside shop", once `learn` has read it.
pub(super) fn text(path: &Path, cx: &App) -> Option<String> {
    let (_, origin) = cx.try_global::<Origins>()?.known.get(path)?;
    Some(match origin.as_ref()? {
        Origin::Worktree(name) => msg("worktree of {}", &[name]),
        Origin::Inside(name) => msg("inside {}", &[name]),
    })
}

/// Read what these projects belong to in the background.
pub(super) fn learn(paths: impl IntoIterator<Item = PathBuf>, cx: &mut App) {
    let origins = cx.default_global::<Origins>();
    for path in paths {
        let known = origins.known.get(&path);
        if known.is_none_or(|(read, _)| read.elapsed() > FRESH) && !origins.queue.contains(&path) {
            origins.queue.push_back(path);
        }
    }
    if origins.worker.is_some() || origins.queue.is_empty() {
        return;
    }
    let worker = cx.spawn(async move |cx| {
        while let Some(path) = cx.update(|cx| {
            let origins = cx.default_global::<Origins>();
            let next = origins.queue.pop_front();
            if next.is_none() {
                origins.worker = None;
            }
            next
        }) {
            let folder = path.clone();
            let origin = cx.background_spawn(async move { read(&folder) }).await;
            cx.update(|cx| {
                let known = &mut cx.default_global::<Origins>().known;
                let old = known.insert(path, (Instant::now(), origin.clone()));
                if old.and_then(|(_, origin)| origin) == origin {
                    return;
                }
                for view in files_views(cx).into_iter().chain(git_views(cx)) {
                    view.update(cx, Views::origins_changed);
                }
            });
        }
    });
    cx.default_global::<Origins>().worker = Some(worker);
}

fn read(project: &Path) -> Option<Origin> {
    let link = project.join(".git");
    // A server can be away. The table of mounts tells it without asking.
    if files::slow(&link) {
        return None;
    }
    let info = link.symlink_metadata().ok()?;
    if info.is_file()
        && let Some(name) = target(&link).and_then(|dir| main_repository(&project.join(dir)))
    {
        return Some(Origin::Worktree(name));
    }
    if !info.is_file() && !info.is_dir() {
        return None;
    }
    let around = project.ancestors().skip(1).find(|dir| {
        let info = dir.join(".git").symlink_metadata();
        info.is_ok_and(|info| info.is_dir() || info.is_file())
    })?;
    Some(Origin::Inside(short(around)))
}

/// The directory that a `.git` file names.
fn target(link: &Path) -> Option<PathBuf> {
    let mut bytes = Vec::new();
    let file = files::open_no_follow(link).ok()?;
    file.take(LINK + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LINK {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes);
    let path = text.lines().next()?.strip_prefix("gitdir:")?.trim();
    Some(path.into())
}

/// A worktree has its data in `worktrees/NAME` of the main repository, and a
/// submodule in `modules/NAME`.
fn main_repository(data: &Path) -> Option<String> {
    let mut place = PathBuf::new();
    for part in data.components() {
        match part {
            Component::ParentDir => {
                place.pop();
            }
            Component::CurDir => {}
            part => place.push(part),
        }
    }
    let list = place.parent().filter(|list| list.ends_with("worktrees"))?;
    let repository = list.parent()?;
    // A submodule can have the name worktrees/NAME.
    if repository.ends_with(".git/modules") {
        return None;
    }
    // The folder around .git or .bare has the name that people know. Another
    // hidden folder, such as ~/.dotfiles, is a bare repository of its own.
    let name = repository.file_name()?;
    let main = if name == ".git" || name == ".bare" {
        repository.parent()?
    } else {
        repository
    };
    main.file_name()?;
    Some(short(main))
}

/// The name of a folder. A file that anybody wrote can hold a long one.
fn short(path: &Path) -> String {
    let name = filename(path);
    if name.chars().count() <= NAME {
        return name;
    }
    let start: String = name.chars().take(NAME - 1).collect();
    format!("{start}…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_git_file_and_the_folders_around_name_the_origin() {
        let temp = files::tempdir().unwrap();
        let root = temp.path();
        let folder = |name: &str| {
            let path = root.join(name);
            fs::create_dir_all(&path).unwrap();
            path
        };
        let linked = |name: &str, target: &str| {
            let path = folder(name);
            fs::write(path.join(".git"), format!("gitdir: {target}\n")).unwrap();
            path
        };
        let worktree = |name: &str| Some(Origin::Worktree(name.into()));
        let inside = |name: &str| Some(Origin::Inside(name.into()));

        folder("shop/.git");
        assert_eq!(read(&root.join("shop")), None);
        // Only a repository of its own has an origin.
        assert_eq!(read(&folder("shop/src")), None);
        folder("shop/vendor/parts/.git");
        assert_eq!(read(&root.join("shop/vendor/parts")), inside("shop"));

        // None of these targets exists. Their names are enough.
        let main = root.join("shop/.git/worktrees/returns");
        for (name, target, origin) in [
            ("returns", main.to_str().unwrap(), worktree("shop")),
            ("near", "../shop/.git/worktrees/near", worktree("shop")),
            ("shop/wt", "../.git/worktrees/wt", worktree("shop")),
            ("bare", "/srv/shop.git/worktrees/a", worktree("shop.git")),
            ("hidden", "/srv/shop/.bare/worktrees/a", worktree("shop")),
            (
                "dots",
                "/home/sam/.dotfiles/worktrees/a",
                worktree(".dotfiles"),
            ),
            ("tree", "/a/.git/modules/lib/worktrees/b", worktree("lib")),
            ("shop/lib", "../.git/modules/lib", inside("shop")),
            ("shop/odd", "../.git/modules/worktrees/x", inside("shop")),
            ("apart", "/srv/data", None),
            ("top", "/.git/worktrees/x", None),
            ("up", "../../../../../../../../../..", None),
        ] {
            assert_eq!(read(&linked(name, target)), origin, "{name}");
        }
    }

    #[test]
    fn a_git_file_from_elsewhere_stays_small_and_readable() {
        let temp = files::tempdir().unwrap();
        let read_as = |text: &str| {
            fs::write(temp.path().join(".git"), text).unwrap();
            read(temp.path())
        };
        let named = |name: &str| read_as(&format!("gitdir: /{name}/.git/worktrees/x\n"));
        assert_eq!(
            named("a\u{202e}b\tc"),
            Some(Origin::Worktree("a⇄b�c".into()))
        );
        let Some(Origin::Worktree(long)) = named(&"é".repeat(200)) else {
            panic!("no name");
        };
        assert_eq!(long.chars().count(), NAME);
        assert_eq!(named(&"a".repeat(LINK as usize)), None);
        assert_eq!(read_as(""), None);
        assert_eq!(read_as("/shop/.git/worktrees/x"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_followed() {
        let temp = files::tempdir().unwrap();
        let project = temp.path().join("project");
        fs::create_dir(&project).unwrap();
        let target = temp.path().join("target");
        fs::write(&target, "gitdir: /shop/.git/worktrees/x\n").unwrap();
        std::os::unix::fs::symlink(&target, project.join(".git")).unwrap();
        assert_eq!(read(&project), None);
    }
}
