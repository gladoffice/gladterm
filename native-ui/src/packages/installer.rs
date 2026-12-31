//! Keep the bytes across both the launcher's permission question and Settings review.
use super::{
    MANIFEST, Package, file_names, inspect, open, open_file, portable, read, real_folder, saved,
    valid_id,
};
use crate::{i18n::tr, platform::files, plugin_paths, theme::Preferences};
use anyhow::{Context, Result, anyhow, ensure};
use gladterm_control::permission::Saved;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

type Contents = BTreeMap<String, Vec<u8>>;

/// The files of one copy of a plugin. Another copy can have the same ID.
pub(crate) type Revision = [u8; 32];

pub(super) fn revision(package: &Package) -> Result<Revision> {
    let mut hash = Sha256::new();
    let mut bytes = Vec::new();
    for name in &package.files {
        bytes.clear();
        // Nothing reads more than the first MiB of a file.
        let file = open_file(&package.folder, name)?;
        file.take((1 << 20) + 1).read_to_end(&mut bytes)?;
        for part in [name.as_bytes(), &bytes] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
    }
    Ok(hash.finalize().into())
}

/// The copy that is installed now.
pub(crate) fn current(id: &str) -> Result<Revision> {
    revision(&open(&plugin_paths::directory()?, id).map_err(anyhow::Error::msg)?)
}

/// Save "Always allow" for the copy of a plugin that asked. Another one can have
/// taken its place while the question was open, also from another window.
pub(crate) fn remember(
    id: &str,
    asked: Option<Revision>,
    saved: &Saved,
    in_use: Preferences,
) -> Result<Preferences> {
    let place = (plugin_paths::directory()?, Preferences::path()?);
    remember_in((&place.0, &place.1), id, asked, saved, in_use)
}

fn remember_in(
    (dir, settings): (&Path, &Path),
    id: &str,
    asked: Option<Revision>,
    saved: &Saved,
    in_use: Preferences,
) -> Result<Preferences> {
    // No installation can come between the comparison and the change.
    let _guard = lock(dir)?;
    let now = open(dir, id).ok().and_then(|p| revision(&p).ok());
    ensure!(
        asked.is_some() && asked == now,
        tr("The plugin changed after it asked.")
    );
    Preferences::change(settings, in_use, |p| p.allow(saved))
}

pub(crate) struct Review {
    pub source: String,
    pub dest: PathBuf,
    pub id: String,
    pub previous: Option<Contents>,
    pub next: Contents,
}

fn contents(folder: &Path, files: Vec<String>) -> Result<Contents> {
    let mut total = 0;
    let mut data = BTreeMap::new();
    for name in files {
        let limit = match name.as_str() {
            "plugin.toml" => MANIFEST,
            "main.lua" => 256 << 10,
            _ => 1 << 20,
        };
        let bytes = read(folder, &name, limit).map_err(anyhow::Error::msg)?;
        total += bytes.len();
        ensure!(total <= 16 << 20, tr("Reduce this plugin to 16 MiB."));
        data.insert(name, bytes);
    }
    Ok(data)
}

/// Whether an entry is stored with exactly this name. On a disk that ignores case
/// the path of `cat` also leads to `Cat`, which is another plugin.
fn stored(path: &Path) -> io::Result<bool> {
    let entries = match fs::read_dir(path.parent().unwrap()) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        entries => entries?,
    };
    for entry in entries {
        if Some(&*entry?.file_name()) == path.file_name() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn exists(folder: &Path) -> Result<bool> {
    if !stored(folder)? {
        return Ok(false);
    }
    real_folder(folder).map_err(anyhow::Error::msg)?;
    Ok(true)
}

/// An update can replace a copy that does not work or is for another `api`.
fn installed(dest: &Path) -> Result<Option<Contents>> {
    if !exists(dest)? {
        return Ok(None);
    }
    contents(dest, file_names(dest).map_err(anyhow::Error::msg)?).map(Some)
}

/// One update of the plugins at a time.
pub(crate) struct Lock(fs::File);

impl Lock {
    pub(crate) fn new(dir: &Path) -> Result<Self> {
        let file = files::lock_file(dir)?;
        file.try_lock()
            .context(tr("Another update is in progress. Try again."))?;
        Ok(Self(file))
    }
}

impl Drop for Lock {
    /// A program that starts at this moment has a copy of the file until it runs.
    /// Closing ours would leave the lock to that copy.
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn lock(dir: &Path) -> Result<Lock> {
    files::create_private_dir(dir)?;
    Lock::new(dir)
}

fn require_off(settings: &Path, id: &str) -> Result<()> {
    let saved = Preferences::read_from(settings)?;
    ensure!(
        !saved.is_some_and(|(saved, ..)| saved.enabled_plugins.iter().any(|name| name == id)),
        tr("Turn off this plugin in Settings first.")
    );
    Ok(())
}

/// "Always allow" was for the files that were here, not for others with this ID.
/// Without a settings file there are no answers.
fn forget(settings: &Path, id: &str) -> Result<Vec<Saved>> {
    let mut gone = vec![];
    Preferences::change(settings, Preferences::default(), |p| {
        gone = p.forget_plugin(id);
    })?;
    Ok(gone)
}

impl Review {
    pub fn open(path: String, dir: &Path) -> Result<Self> {
        let folder = Path::new(&path);
        ensure!(
            !path.chars().any(char::is_control)
                && !folder.components().any(|part| part == Component::ParentDir),
            tr("Choose a local folder without .. in its path.")
        );
        let id = folder
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|id| valid_id(id))
            .context(tr("Choose a plugin folder named after its ID."))?
            .to_owned();
        portable(&id).map_err(anyhow::Error::msg)?;
        let dest = dir.join(&id);
        // Strip a trailing slash before checking for a link at the root.
        let package = inspect(folder.with_file_name(&id), &id).map_err(anyhow::Error::msg)?;
        let next = contents(&package.folder, package.files)?;
        // Compile only. Top-level Lua must not run during review.
        let lua = std::str::from_utf8(&next["main.lua"]).context(tr("Choose a UTF-8 plugin."))?;
        mlua::Lua::new()
            .load(lua)
            .set_mode(mlua::chunk::ChunkMode::Text)
            .into_function()
            .map_err(|e| {
                anyhow!(crate::i18n::msg(
                    "Fix the Lua syntax before installing. {}",
                    &[&e]
                ))
            })?;
        let previous = installed(&dest)?;
        ensure!(
            previous.as_ref() != Some(&next),
            crate::i18n::msg("{} is already up to date.", &[&id])
        );
        Ok(Self {
            source: path,
            dest,
            id,
            previous,
            next,
        })
    }

    pub fn save(&self) -> Result<()> {
        self.publish(&Preferences::path()?)
    }

    fn publish(&self, settings: &Path) -> Result<()> {
        let dir = self.dest.parent().unwrap();
        let _guard = lock(dir)?;
        if self.previous.is_none() {
            require_off(settings, &self.id)?;
        }
        let stage = tempfile::tempdir_in(dir)?;
        for (name, bytes) in &self.next {
            let path = stage.path().join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::File::create_new(path)?.write_all(bytes)?;
        }
        let changed =
            tr("The installed file changed. Choose it again to review the latest changes.");
        ensure!(
            installed(stage.path())?.as_ref() == Some(&self.next),
            changed
        );
        ensure!(installed(&self.dest)? == self.previous, changed);
        // Before the new files are there, so that they never have the answers.
        let answers = forget(settings, &self.id)?;
        let result = self.replace(stage, dir);
        if result.is_err() {
            self.put_back(settings, &answers);
        }
        result
    }

    /// Only the old files get their answers back. The new ones can still be in
    /// their place after a failure. Losing the answers is harmless.
    fn put_back(&self, settings: &Path, answers: &[Saved]) {
        if installed(&self.dest).is_ok_and(|now| now == self.previous) {
            let _ = Preferences::change(settings, Preferences::default(), |p| {
                answers.iter().for_each(|saved| p.allow(saved));
            });
        }
    }

    /// Move the checked files into place and keep the last version.
    fn replace(&self, stage: tempfile::TempDir, dir: &Path) -> Result<()> {
        if self.previous.is_none() {
            files::rename_new(stage.path(), &self.dest)?;
            return Ok(());
        }
        let backup = dir.join(format!(".{}.previous", self.id));
        let replace = exists(&backup)?;
        files::exchange_dirs(stage.path(), &self.dest).context(tr(
            "Cannot swap plugin folders here. Check file system support and permissions.",
        ))?;
        let saved = if replace {
            files::exchange_dirs(stage.path(), &backup)
        } else {
            files::rename_new(stage.path(), &backup)
        };
        if let Err(error) = saved {
            if let Err(rollback) = files::exchange_dirs(stage.path(), &self.dest) {
                let previous = stage.keep();
                return Err(anyhow!("{error}: {rollback} ({})", previous.display()));
            }
            return Err(error.into());
        }
        Ok(())
    }
}

/// The launcher waits for a complete snapshot before asking the service.
pub(crate) fn install(path: String) -> Result<()> {
    let review = Review::open(path, &plugin_paths::directory()?)?;
    ensure!(
        review.previous.is_none(),
        "To update a folder, open Plugins and use Paste path to review the changes."
    );
    println!("ready");
    io::stdout().flush()?;
    let mut answer = [0];
    if io::stdin().read(&mut answer)? == 1 && answer == [1] {
        review.save()?;
        println!("Installed {}", review.dest.display());
    }
    Ok(())
}

/// Whether anything of this plugin was there. Its folder can be gone already.
pub(crate) fn remove(id: &str) -> Result<bool> {
    let (dir, state) = (plugin_paths::directory()?, saved::path(id)?);
    let found = remove_from(&dir, &Preferences::path()?, &state, id)?;
    if found {
        println!("Removed {id}.");
    }
    Ok(found)
}

fn remove_from(dir: &Path, settings: &Path, state: &Path, id: &str) -> Result<bool> {
    let _guard = lock(dir)?;
    require_off(settings, id)?;
    let current = dir.join(id);
    let installed = exists(&current)?;
    let backup = dir.join(format!(".{id}.previous"));
    let replaced = exists(&backup)?;
    let has_state = stored(state)?;
    if !installed && !replaced && !has_state {
        return Ok(false);
    }
    // Windows moves no folder with an open file in it, and deleting could stop
    // halfway. So both versions move and the settings change before
    // anything is deleted. An error of the deletion names what is left.
    let gone = tempfile::tempdir_in(dir)?;
    let mut moved = Vec::new();
    let mut set_aside = || -> Result<()> {
        for (there, from, name) in [
            (installed, &current, "current"),
            (replaced, &backup, "previous"),
        ] {
            if there {
                let to = gone.path().join(name);
                fs::rename(from, &to)?;
                moved.push((from, to));
            }
        }
        forget(settings, id)?;
        Ok(())
    };
    if let Err(error) = set_aside() {
        let mut stuck = None;
        for (from, to) in moved {
            stuck = fs::rename(to, from).err().or(stuck);
        }
        if let Some(stuck) = stuck {
            let kept = gone.keep();
            return Err(anyhow!("{error:#}: {stuck} ({})", kept.display()));
        }
        return Err(error);
    }
    gone.close()?;
    // An installation keeps it, so that no failure there can lose it.
    if has_state {
        saved::forget(state).with_context(|| state.display().to_string())?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::theme;

    fn example() -> (tempfile::TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("cat");
        fs::create_dir(&folder).unwrap();
        fs::write(
            folder.join("plugin.toml"),
            "id='cat'\nname='Cat'\nversion='1'\napi=0\nplaces=['status']\n",
        )
        .unwrap();
        fs::write(folder.join("main.lua"), "error('do not run')").unwrap();
        (root, folder)
    }

    #[test]
    fn install_keeps_the_reviewed_files_and_offers_the_selected_theme() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let manifest = folder.join("plugin.toml");
        let original = fs::read_to_string(&manifest).unwrap();
        for path in ["../outside", "/a", "C:/a", "a\\b", "missing"] {
            fs::write(&manifest, format!("{original}themes=['{path}']")).unwrap();
            assert!(Review::open(folder.display().to_string(), &dir).is_err());
        }
        fs::write(&manifest, format!("{original}themes=['colors/test.json']")).unwrap();
        fs::create_dir(folder.join("colors")).unwrap();
        let mut scheme = serde_json::json!({
            "name": "Kitten", "background": "#000000", "foreground": "#ffffff",
        });
        for color in [
            "black", "red", "green", "yellow", "blue", "purple", "cyan", "white",
        ] {
            scheme[color] = "#123456".into();
        }
        let file = folder.join("colors/test.json");
        fs::write(&file, serde_json::json!({"schemes": [scheme]}).to_string()).unwrap();
        let review = Review::open(folder.display().to_string(), &dir).unwrap();
        fs::write(file, "changed").unwrap();
        fs::write(folder.join("main.lua"), "changed").unwrap();
        review.publish(&settings).unwrap();
        let package = open(&dir, "cat").unwrap();
        assert_eq!(package.themes, ["colors/test.json"]);
        assert_eq!(
            theme(&package.folder, &package.themes[0]).unwrap()[0].name,
            "Kitten"
        );
        assert_eq!(
            fs::read_to_string(package.folder.join("main.lua")).unwrap(),
            "error('do not run')"
        );
        assert!(review.publish(&settings).is_err());
    }

    #[test]
    fn updates_reject_stale_reviews_and_keep_just_the_last_version() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        review().publish(&settings).unwrap();
        fs::write(folder.join("main.lua"), "return 2").unwrap();
        let second = review();
        fs::write(folder.join("main.lua"), "return 3").unwrap();
        let stale = review();
        second.publish(&settings).unwrap();
        assert!(stale.publish(&settings).is_err());
        review().publish(&settings).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("cat/main.lua")).unwrap(),
            "return 3"
        );
        assert_eq!(
            fs::read_to_string(dir.join(".cat.previous/main.lua")).unwrap(),
            "return 2"
        );
        let names = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name());
        // Windows keeps the file for the lock.
        let mut names: Vec<_> = names.filter(|name| name != ".lock").collect();
        names.sort_unstable();
        assert_eq!(names, [".cat.previous", "cat"]);
        assert_eq!(
            crate::packages::list(&dir, &["cat".into()]).unwrap().len(),
            1
        );
    }

    #[test]
    fn a_copy_that_does_not_work_can_be_replaced_and_removed() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let state = root.path().join("state.json");
        let publish = |lua: &str| {
            fs::write(folder.join("main.lua"), lua).unwrap();
            let review = Review::open(folder.display().to_string(), &dir).unwrap();
            review.publish(&settings).unwrap();
        };
        let (current, backup) = (dir.join("cat"), dir.join(".cat.previous"));
        let read = |folder: &Path| fs::read_to_string(folder.join("main.lua")).unwrap();
        publish("return 1");
        fs::write(current.join("plugin.toml"), "api = 1").unwrap();
        publish("return 2");
        assert_eq!(
            (read(&current), read(&backup)),
            ("return 2".into(), "return 1".into())
        );
        // The last version is the broken one now.
        publish("return 3");
        assert_eq!(
            (read(&current), read(&backup)),
            ("return 3".into(), "return 2".into())
        );
        for folder in [&current, &backup] {
            fs::write(folder.join("plugin.toml"), "[").unwrap();
            fs::remove_file(folder.join("main.lua")).unwrap();
        }
        remove_from(&dir, &settings, &state, "cat").unwrap();
        assert!(!current.exists() && !backup.exists());
    }

    fn answer(agent: &str) -> Saved {
        serde_json::from_value(serde_json::json!({"agent": agent, "level": "read"})).unwrap()
    }

    fn answers(settings: &Path) -> Vec<Saved> {
        let saved = Preferences::read_from(settings).unwrap();
        saved.map_or_else(Vec::new, |(saved, ..)| saved.agent_permissions)
    }

    #[test]
    fn only_an_update_that_happens_forgets_the_answers() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        review().publish(&settings).unwrap();
        assert!(!settings.exists());
        let both = [answer("plugin:cat"), answer("claude")];
        let allow = || {
            let add = |p: &mut Preferences| both.iter().for_each(|saved| p.allow(saved));
            Preferences::change(&settings, Preferences::default(), add).unwrap();
        };
        allow();
        fs::write(folder.join("main.lua"), "return 2").unwrap();
        let stale = review();
        fs::write(folder.join("main.lua"), "return 3").unwrap();
        // Somebody else installs at this moment.
        let guard = lock(&dir).unwrap();
        assert!(review().publish(&settings).is_err());
        drop(guard);
        assert_eq!(answers(&settings), both);
        review().publish(&settings).unwrap();
        assert_eq!(answers(&settings), both[1..]);
        allow();
        assert!(stale.publish(&settings).is_err());
        assert_eq!(answers(&settings), [&both[1..], &both[..1]].concat());
        // The new files cannot get into place.
        fs::write(folder.join("main.lua"), "return 4").unwrap();
        let backup = dir.join(".cat.previous");
        fs::rename(&backup, dir.join("away")).unwrap();
        fs::write(&backup, "").unwrap();
        assert!(review().publish(&settings).is_err());
        assert_eq!(answers(&settings).len(), 2);
        assert_eq!(
            fs::read_to_string(dir.join("cat/main.lua")).unwrap(),
            "return 3"
        );
        // They got into place, and nothing could move them away again.
        let failed = review();
        let gone = forget(&settings, "cat").unwrap();
        fs::write(dir.join("cat/main.lua"), "return 4").unwrap();
        failed.put_back(&settings, &gone);
        assert_eq!(answers(&settings), both[1..]);
    }

    #[test]
    fn an_answer_for_the_last_version_is_not_saved() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        let installed = || revision(&open(&dir, "cat").unwrap()).unwrap();
        let remember = |asked| {
            let saved = answer("plugin:cat");
            remember_in(
                (&dir, &settings),
                "cat",
                asked,
                &saved,
                Preferences::default(),
            )
        };
        review().publish(&settings).unwrap();
        let first = installed();
        fs::write(folder.join("main.lua"), "return 2").unwrap();
        review().publish(&settings).unwrap();
        // The question of the first version is still open in some window.
        assert_ne!(first, installed());
        for asked in [Some(first), None] {
            assert!(remember(asked).is_err());
            assert!(answers(&settings).is_empty());
        }
        remember(Some(installed())).unwrap();
        assert_eq!(answers(&settings), [answer("plugin:cat")]);
    }

    #[test]
    fn oversized_and_excess_files_are_refused_before_installation() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let review = || Review::open(folder.display().to_string(), &dir);
        let file = fs::File::create(folder.join("image")).unwrap();
        file.set_len((1 << 20) + 1).unwrap();
        assert!(review().is_err());
        file.set_len(1).unwrap();
        for i in 0..254 {
            fs::write(folder.join(i.to_string()), "").unwrap();
        }
        assert!(review().is_err());
        assert!(!dir.exists());
    }

    /// Another program can read a file of the installed plugin at any moment.
    #[cfg(windows)]
    #[test]
    fn an_open_file_leaves_a_whole_plugin() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        let (root, folder) = example();
        fs::create_dir(folder.join("images")).unwrap();
        fs::write(folder.join("images/cat.png"), "first").unwrap();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let state = root.path().join("state.json");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        let backup = dir.join(".cat.previous");
        let now = |folder: &Path| installed(folder).unwrap();
        let names = || {
            let names = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name());
            let mut names: Vec<_> = names.filter(|name| name != ".lock").collect();
            names.sort_unstable();
            names
        };
        review().publish(&settings).unwrap();
        let first = now(&dir.join("cat"));
        let allow = |p: &mut Preferences| p.allow(&answer("plugin:cat"));
        Preferences::change(&settings, Preferences::default(), allow).unwrap();
        fs::write(folder.join("images/cat.png"), "second").unwrap();
        let update = review();
        let hold = |share: u32| {
            let mut file = fs::File::options();
            file.read(true).share_mode(share);
            file.open(dir.join("cat/images/cat.png")).unwrap()
        };

        // This one lets nobody move or delete the file.
        let held = hold(FILE_SHARE_READ.0);
        let error = update.publish(&settings).unwrap_err();
        println!("update: {error:?}");
        assert_eq!(now(&dir.join("cat")), first);
        assert_eq!(answers(&settings), [answer("plugin:cat")]);
        assert_eq!(names(), ["cat"]);
        let error = remove_from(&dir, &settings, &state, "cat").unwrap_err();
        println!("removal: {error:?}");
        assert_eq!(now(&dir.join("cat")), first);
        assert_eq!(names(), ["cat"]);
        drop(held);

        // Most programs share more. Either version is fine, but only as a whole.
        let held = hold((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0);
        let result = update.publish(&settings);
        println!("update of a shared file: {result:?}");
        if result.is_err() {
            assert_eq!(now(&dir.join("cat")), first);
            assert_eq!(names(), ["cat"]);
            drop(held);
            update.publish(&settings).unwrap();
        }
        assert_eq!(now(&dir.join("cat")).as_ref(), Some(&update.next));
        assert_eq!(now(&backup), first);
        assert_eq!(names(), [".cat.previous", "cat"]);

        // The last version is in use, so it cannot give up its place.
        let held = fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(backup.join("main.lua"))
            .unwrap();
        fs::write(folder.join("main.lua"), "return 3").unwrap();
        let third = review();
        assert!(third.publish(&settings).is_err());
        assert_eq!(now(&dir.join("cat")).as_ref(), Some(&update.next));
        assert_eq!(now(&backup), first);
        assert_eq!(names(), [".cat.previous", "cat"]);
        drop(held);
        third.publish(&settings).unwrap();

        // A removal that fails keeps both versions and the answer.
        Preferences::change(&settings, Preferences::default(), allow).unwrap();
        let held = hold(FILE_SHARE_READ.0);
        assert!(remove_from(&dir, &settings, &state, "cat").is_err());
        assert_eq!(now(&dir.join("cat")).as_ref(), Some(&third.next));
        assert_eq!(now(&backup).as_ref(), Some(&update.next));
        assert_eq!(answers(&settings), [answer("plugin:cat")]);
        assert_eq!(names(), [".cat.previous", "cat"]);
        drop(held);
        let held = fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(backup.join("main.lua"))
            .unwrap();
        assert!(remove_from(&dir, &settings, &state, "cat").is_err());
        assert_eq!(now(&dir.join("cat")).as_ref(), Some(&third.next));
        assert_eq!(now(&backup).as_ref(), Some(&update.next));
        assert_eq!(answers(&settings), [answer("plugin:cat")]);
        assert_eq!(names(), [".cat.previous", "cat"]);
        drop(held);
        remove_from(&dir, &settings, &state, "cat").unwrap();
        assert!(names().is_empty() && answers(&settings).is_empty());
    }

    /// Linux moves a folder to another one only if its owner may write to it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_removal_that_fails_puts_the_plugin_back() {
        use std::os::unix::fs::PermissionsExt;
        if rustix::process::geteuid().is_root() {
            return;
        }
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let state = root.path().join("state.json");
        fs::write(&state, "1").unwrap();
        for lua in ["return 1", "return 2"] {
            fs::write(folder.join("main.lua"), lua).unwrap();
            let review = Review::open(folder.display().to_string(), &dir).unwrap();
            review.publish(&settings).unwrap();
        }
        let allow = |p: &mut Preferences| p.allow(&answer("plugin:cat"));
        Preferences::change(&settings, Preferences::default(), allow).unwrap();
        let (current, backup) = (dir.join("cat"), dir.join(".cat.previous"));
        let both = || [&current, &backup].map(|folder| installed(folder).unwrap());
        let before = both();
        let mode = |mode| fs::set_permissions(&backup, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o555);
        let result = remove_from(&dir, &settings, &state, "cat");
        mode(0o755);
        assert!(result.is_err());
        assert_eq!(both(), before);
        assert!(before.iter().all(Option::is_some) && state.exists());
        assert_eq!(answers(&settings), [answer("plugin:cat")]);
        assert!(remove_from(&dir, &settings, &state, "cat").unwrap());
        assert!(!current.exists() && !backup.exists() && !state.exists());
    }

    /// The disks of macOS and Windows find `Cat` by the name `cat`.
    #[test]
    fn another_spelling_is_another_plugin() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let (state, other) = (root.path().join("Cat.json"), root.path().join("cat.json"));
        fs::write(&state, "1").unwrap();
        let manifest = fs::read_to_string(folder.join("plugin.toml")).unwrap();
        let upper = root.path().join("upper/Cat");
        fs::create_dir_all(&upper).unwrap();
        for lua in ["return 1", "return 2"] {
            fs::write(upper.join("main.lua"), lua).unwrap();
            fs::write(
                upper.join("plugin.toml"),
                manifest.replace("id='cat'", "id='Cat'"),
            )
            .unwrap();
            let review = Review::open(upper.display().to_string(), &dir).unwrap();
            review.publish(&settings).unwrap();
        }
        let switch = |p: &mut Preferences| p.enabled_plugins = vec!["Cat".into()];
        Preferences::change(&settings, Preferences::default(), switch).unwrap();
        let both = || ["Cat", ".Cat.previous"].map(|name| installed(&dir.join(name)).unwrap());
        let before = both();
        assert!(before.iter().all(Option::is_some));
        assert!(!remove_from(&dir, &settings, &other, "cat").unwrap());
        let review = Review::open(folder.display().to_string(), &dir).unwrap();
        assert!(review.previous.is_none());
        // Only a disk that keeps both names has a place for it.
        let same = dir.join("cat").exists();
        assert_eq!(review.publish(&settings).is_err(), same);
        assert_eq!(both(), before);
        assert!(state.exists());
    }

    #[test]
    fn removal_takes_the_last_version_with_it() {
        let (root, cat) = example();
        // This ID is also the name of a folder that the removal uses.
        let folder = root.path().join("previous");
        fs::rename(cat, &folder).unwrap();
        let manifest = fs::read_to_string(folder.join("plugin.toml")).unwrap();
        fs::write(
            folder.join("plugin.toml"),
            manifest.replace("'cat'", "'previous'"),
        )
        .unwrap();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        let state = root.path().join("state.json");
        fs::write(&state, "1").unwrap();
        review().publish(&settings).unwrap();
        fs::write(folder.join("main.lua"), "return 2").unwrap();
        review().publish(&settings).unwrap();
        let switch = |on: &[&str]| {
            let on = on.iter().map(|id| (*id).to_owned()).collect();
            let change = |p: &mut Preferences| p.enabled_plugins = on;
            Preferences::change(&settings, Preferences::default(), change).unwrap();
        };
        switch(&["previous"]);
        assert!(remove_from(&dir, &settings, &state, "previous").is_err());
        assert!(dir.join("previous/main.lua").exists() && state.exists());
        switch(&[]);
        remove_from(&dir, &settings, &state, "previous").unwrap();
        assert!(!state.exists());
        let names = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name());
        assert_eq!(names.filter(|name| name != ".lock").count(), 0);
        // Someone deleted the folder. The rest still goes, once.
        fs::create_dir(dir.join(".previous.previous")).unwrap();
        fs::write(&state, "1").unwrap();
        assert!(remove_from(&dir, &settings, &state, "previous").unwrap());
        assert!(!dir.join(".previous.previous").exists() && !state.exists());
        assert!(!remove_from(&dir, &settings, &state, "previous").unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn links_and_special_files_are_rejected() {
        use std::os::unix::{fs::symlink, net::UnixListener};
        for name in ["link", "hard", "socket", "NUL.txt", "a\\b"] {
            let (root, folder) = example();
            let path = folder.join(name);
            match name {
                "link" => symlink("main.lua", path).unwrap(),
                "hard" => fs::hard_link(folder.join("main.lua"), path).unwrap(),
                "socket" => drop(UnixListener::bind(path).unwrap()),
                _ => fs::write(path, "").unwrap(),
            }
            assert!(
                Review::open(folder.display().to_string(), &root.path().join("plugins")).is_err()
            );
        }
    }
}
