//! Keep the bytes across both the launcher's permission question and Settings review.
use super::{MANIFEST, Package, inspect, open, portable, read, saved, valid_id};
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

/// The plugin in this folder and which copy it is. Everything about this copy
/// comes from here, so that nobody checks one and uses another.
pub(super) fn inspected(dir: &Path, id: &str) -> Result<(Package, Revision)> {
    let package = open(dir, id).map_err(anyhow::Error::msg)?;
    let revision = revision(&package)?;
    Ok((package, revision))
}

/// Fails for more than an installer accepts, so that no byte is left out.
pub(super) fn revision(package: &Package) -> Result<Revision> {
    let mut hash = Sha256::new();
    let mut add = |part: &[u8]| {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    };
    for (name, bytes) in &contents(package)? {
        add(name.as_bytes());
        add(bytes);
    }
    // The manifest can have changed after it was read for this.
    package.program.iter().for_each(|part| add(part.as_bytes()));
    Ok(hash.finalize().into())
}

pub(super) fn digest(revision: &Revision) -> String {
    revision.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Allow the program of the copy that Settings showed, and of no other one.
pub(crate) fn allow_program(
    id: &str,
    shown: Option<Revision>,
    in_use: Preferences,
) -> Result<Preferences> {
    let dir = plugin_paths::directory()?;
    let _guard = lock(&dir)?;
    check_shown(&dir, id, shown)?;
    Preferences::change(&Preferences::path()?, in_use, |p| {
        let copy = shown.as_ref().map(digest).unwrap_or_default();
        p.plugin_programs.insert(id.into(), copy);
    })
}

fn check_shown(dir: &Path, id: &str, shown: Option<Revision>) -> Result<()> {
    ensure!(
        shown.is_some() && shown == Some(inspected(dir, id)?.1),
        tr("The installed file changed. Choose it again to review the latest changes.")
    );
    Ok(())
}

/// The copy that is installed now.
pub(crate) fn current(id: &str) -> Result<Revision> {
    Ok(inspected(&plugin_paths::directory()?, id)?.1)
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
    let now = inspected(dir, id).ok().map(|(_, now)| now);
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
    /// The user has to turn the plugin on again after this, because the new copy
    /// has a program and the user allowed another one at most.
    pub turns_off: bool,
}

fn contents(package: &Package) -> Result<Contents> {
    let mut total = 0;
    let mut data = BTreeMap::new();
    for name in &package.files {
        let limit = match name.as_str() {
            "plugin.toml" => MANIFEST,
            "main.lua" => 256 << 10,
            _ => 1 << 20,
        };
        let bytes = read(&package.folder, name, limit).map_err(anyhow::Error::msg)?;
        total += bytes.len();
        ensure!(total <= 16 << 20, tr("Reduce this plugin to 16 MiB."));
        data.insert(name.clone(), bytes);
    }
    Ok(data)
}

fn installed(dest: &Path, id: &str) -> Result<Option<Contents>> {
    match dest.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        result => {
            result?;
            let package = inspect(dest.into(), id).map_err(anyhow::Error::msg)?;
            contents(&package).map(Some)
        }
    }
}

fn lock(dir: &Path) -> Result<fs::File> {
    files::create_private_dir(dir)?;
    let guard = files::lock_file(dir)?;
    guard
        .try_lock()
        .context(tr("Another update is in progress. Try again."))?;
    Ok(guard)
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
/// Returns the settings from before.
fn forget(settings: &Path, id: &str, off: bool) -> Result<Preferences> {
    let mut before = Preferences::default();
    Preferences::change(settings, Preferences::default(), |p| {
        before = p.clone();
        p.replace_plugin(id, off);
    })?;
    Ok(before)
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
        let next = contents(&package)?;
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
        let previous = installed(&dest, &id)?;
        ensure!(
            previous.as_ref() != Some(&next),
            crate::i18n::msg("{} is already up to date.", &[&id])
        );
        Ok(Self {
            source: path,
            dest,
            id,
            turns_off: previous.is_some() && !package.program.is_empty(),
            previous,
            next,
        })
    }

    pub fn save(&self) -> Result<()> {
        self.publish(&Preferences::path()?, &saved::path(&self.id)?)
    }

    fn publish(&self, settings: &Path, state: &Path) -> Result<()> {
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
            installed(stage.path(), &self.id)?.as_ref() == Some(&self.next),
            changed
        );
        ensure!(installed(&self.dest, &self.id)? == self.previous, changed);
        // Before the new files are there, so that they never have the answers.
        let before = forget(settings, &self.id, self.turns_off)?;
        let result = self.replace(stage, dir);
        if result.is_err() {
            self.put_back(settings, &before);
        } else if self.previous.is_none() {
            // A folder with this ID can have gone without its state.
            saved::forget(state)?;
        }
        result
    }

    /// Only the old files get back what they had. The new ones can still be in
    /// their place after a failure. Losing the answers is harmless.
    fn put_back(&self, settings: &Path, before: &Preferences) {
        if installed(&self.dest, &self.id).is_ok_and(|now| now == self.previous) {
            let _ = Preferences::change(settings, Preferences::default(), |p| {
                before
                    .clone()
                    .forget_plugin(&self.id)
                    .iter()
                    .for_each(|saved| p.allow(saved));
                if let Some(copy) = before.plugin_programs.get(&self.id) {
                    p.plugin_programs.insert(self.id.clone(), copy.clone());
                }
                if self.turns_off && before.enabled_plugins.contains(&self.id) {
                    p.enabled_plugins.push(self.id.clone());
                }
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
        let replace = installed(&backup, &self.id)?.is_some();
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

pub(crate) fn remove(id: &str) -> Result<()> {
    let (dir, settings) = (plugin_paths::directory()?, Preferences::path()?);
    let _guard = lock(&dir)?;
    require_off(&settings, id)?;
    let package = open(&dir, id).map_err(anyhow::Error::msg)?;
    Preferences::change(&settings, Preferences::default(), |p| {
        p.forget_plugin(id);
        p.plugin_parts.retain(|_, plugin| plugin != id);
    })?;
    let backup = dir.join(format!(".{id}.previous"));
    if installed(&backup, id)?.is_some() {
        fs::remove_dir_all(backup)?;
    }
    fs::remove_dir_all(package.folder)?;
    saved::forget(&saved::path(id)?)?;
    println!("Removed {id}.");
    Ok(())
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

    impl Review {
        fn put(&self, settings: &Path) -> Result<()> {
            self.publish(settings, &settings.with_file_name("state"))
        }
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
        review.put(&settings).unwrap();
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
        assert!(review.put(&settings).is_err());
    }

    #[test]
    fn updates_reject_stale_reviews_and_keep_just_the_last_version() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        review().put(&settings).unwrap();
        fs::write(folder.join("main.lua"), "return 2").unwrap();
        let second = review();
        fs::write(folder.join("main.lua"), "return 3").unwrap();
        let stale = review();
        second.put(&settings).unwrap();
        assert!(stale.put(&settings).is_err());
        review().put(&settings).unwrap();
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
        assert_eq!(crate::packages::list(&dir).unwrap().len(), 1);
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
        review().put(&settings).unwrap();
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
        assert!(review().put(&settings).is_err());
        drop(guard);
        assert_eq!(answers(&settings), both);
        review().put(&settings).unwrap();
        assert_eq!(answers(&settings), both[1..]);
        allow();
        assert!(stale.put(&settings).is_err());
        assert_eq!(answers(&settings), [&both[1..], &both[..1]].concat());
        // The new files cannot get into place.
        fs::write(folder.join("main.lua"), "return 4").unwrap();
        let backup = dir.join(".cat.previous");
        fs::rename(&backup, dir.join("away")).unwrap();
        fs::write(&backup, "").unwrap();
        assert!(review().put(&settings).is_err());
        assert_eq!(answers(&settings).len(), 2);
        assert_eq!(
            fs::read_to_string(dir.join("cat/main.lua")).unwrap(),
            "return 3"
        );
        // They got into place, and nothing could move them away again.
        let failed = review();
        let gone = forget(&settings, "cat", false).unwrap();
        fs::write(dir.join("cat/main.lua"), "return 4").unwrap();
        failed.put_back(&settings, &gone);
        assert_eq!(answers(&settings), both[1..]);
    }

    #[test]
    fn an_update_with_a_program_waits_for_the_user() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let manifest = folder.join("plugin.toml");
        let original = fs::read_to_string(&manifest).unwrap();
        // Returns whether the plugin is on and may start a program after this.
        let update = |program: &str, version: u8| {
            fs::write(&manifest, format!("{original}{program}# {version}\n")).unwrap();
            let review = Review::open(folder.display().to_string(), &dir).unwrap();
            review.put(&settings).unwrap();
            let read = || Preferences::read_from(&settings).unwrap();
            let after = read().map(|(saved, ..)| {
                let on = saved.enabled_plugins.contains(&"cat".into());
                (on, saved.plugin_programs.contains_key("cat"))
            });
            Preferences::change(&settings, Preferences::default(), |p| {
                p.enabled_plugins = vec!["cat".into()];
                p.plugin_programs.insert("cat".into(), "1".into());
            })
            .unwrap();
            after
        };
        fs::write(&settings, "{}").unwrap();
        assert_eq!(update("", 1), Some((false, false)));
        assert_eq!(update("", 2), Some((true, false)));
        assert_eq!(update("program = ['sh', 'a']\n", 3), Some((false, false)));
        assert_eq!(update("program = ['sh', 'b']\n", 4), Some((false, false)));
        // The files of the program can differ too.
        assert_eq!(update("program = ['sh', 'b']\n", 5), Some((false, false)));
        assert_eq!(update("", 6), Some((true, false)));
    }

    #[test]
    fn an_answer_for_the_last_version_is_not_saved() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        let installed = || inspected(&dir, "cat").unwrap().1;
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
        review().put(&settings).unwrap();
        let first = installed();
        fs::write(folder.join("main.lua"), "return 2").unwrap();
        review().put(&settings).unwrap();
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

    #[test]
    fn a_copy_is_all_of_its_files_and_only_the_shown_one_counts() {
        let (root, folder) = example();
        let copy = || inspected(root.path(), "cat").map(|(_, copy)| copy);
        let shown = copy().unwrap();
        assert!(check_shown(root.path(), "cat", Some(shown)).is_ok());
        assert!(check_shown(root.path(), "cat", None).is_err());
        fs::write(folder.join("new.py"), "").unwrap();
        assert_ne!(copy().unwrap(), shown);
        assert!(check_shown(root.path(), "cat", Some(shown)).is_err());
        // Nothing after the first MiB can differ unnoticed.
        fs::write(folder.join("new.py"), vec![0; (1 << 20) + 1]).unwrap();
        assert!(copy().is_err());
    }

    #[test]
    fn only_an_installation_that_happens_drops_an_old_state() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let settings = root.path().join("settings.json");
        let state = root.path().join("state");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        fs::write(&state, "old").unwrap();
        let late = review();
        review().put(&settings).unwrap();
        assert!(!state.exists());
        fs::write(&state, "1").unwrap();
        assert!(late.put(&settings).is_err());
        assert_eq!(fs::read_to_string(&state).unwrap(), "1");
        // An update keeps it.
        fs::write(folder.join("main.lua"), "return 2").unwrap();
        review().put(&settings).unwrap();
        assert!(state.exists());
    }
}
