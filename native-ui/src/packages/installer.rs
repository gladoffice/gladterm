//! Keep the bytes across both the launcher's permission question and Settings review.
use super::{MANIFEST, inspect, open, portable, read, valid_id};
use crate::{i18n::tr, platform::files, plugin_paths, theme::Preferences};
use anyhow::{Context, Result, anyhow, ensure};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

type Contents = BTreeMap<String, Vec<u8>>;

pub(crate) struct Review {
    pub source: String,
    pub dest: PathBuf,
    pub id: String,
    pub previous: Option<Contents>,
    pub next: Contents,
}

fn contents(folder: PathBuf, id: &str) -> Result<Contents> {
    let package = inspect(folder, id).map_err(anyhow::Error::msg)?;
    let mut total = 0;
    let mut data = BTreeMap::new();
    for name in package.files {
        let limit = match name.as_str() {
            "plugin.toml" => MANIFEST,
            "main.lua" => 256 << 10,
            _ => 1 << 20,
        };
        let bytes = read(&package.folder, &name, limit).map_err(anyhow::Error::msg)?;
        total += bytes.len();
        ensure!(total <= 16 << 20, tr("Reduce this plugin to 16 MiB."));
        data.insert(name, bytes);
    }
    Ok(data)
}

fn installed(dest: &Path, id: &str) -> Result<Option<Contents>> {
    match dest.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        result => {
            result?;
            contents(dest.into(), id).map(Some)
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

fn require_off(id: &str) -> Result<()> {
    ensure!(
        !Preferences::load()?
            .enabled_plugins
            .iter()
            .any(|name| name == id),
        tr("Turn off this plugin in Settings first.")
    );
    Ok(())
}

/// "Always allow" was for the files that were here, not for others with this ID.
fn forget(id: &str) -> Result<()> {
    let mut settings = Preferences::load()?;
    if settings.forget_plugin(id) {
        settings.save()?;
    }
    Ok(())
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
        let next = contents(folder.with_file_name(&id), &id)?;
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
            previous,
            next,
        })
    }

    pub fn save(&self) -> Result<()> {
        if self.previous.is_none() {
            require_off(&self.id)?;
        }
        forget(&self.id)?;
        self.publish()
    }

    fn publish(&self) -> Result<()> {
        let dir = self.dest.parent().unwrap();
        let _guard = lock(dir)?;
        let stage = tempfile::tempdir_in(dir)?;
        for (name, bytes) in &self.next {
            let path = stage.path().join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::File::create_new(path)?.write_all(bytes)?;
        }
        let changed =
            tr("The installed file changed. Choose it again to review the latest changes.");
        ensure!(
            contents(stage.path().into(), &self.id)? == self.next,
            changed
        );
        ensure!(installed(&self.dest, &self.id)? == self.previous, changed);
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
    let dir = plugin_paths::directory()?;
    require_off(id)?;
    let _guard = lock(&dir)?;
    let package = open(&dir, id).map_err(anyhow::Error::msg)?;
    forget(id)?;
    let backup = dir.join(format!(".{id}.previous"));
    if installed(&backup, id)?.is_some() {
        fs::remove_dir_all(backup)?;
    }
    fs::remove_dir_all(package.folder)?;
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

    #[test]
    fn install_keeps_the_reviewed_files_and_offers_the_selected_theme() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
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
        review.publish().unwrap();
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
        assert!(review.publish().is_err());
    }

    #[test]
    fn updates_reject_stale_reviews_and_keep_just_the_last_version() {
        let (root, folder) = example();
        let dir = root.path().join("plugins");
        let review = || Review::open(folder.display().to_string(), &dir).unwrap();
        review().publish().unwrap();
        fs::write(folder.join("main.lua"), "return 2").unwrap();
        let second = review();
        fs::write(folder.join("main.lua"), "return 3").unwrap();
        let stale = review();
        second.publish().unwrap();
        assert!(stale.publish().is_err());
        review().publish().unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("cat/main.lua")).unwrap(),
            "return 3"
        );
        assert_eq!(
            fs::read_to_string(dir.join(".cat.previous/main.lua")).unwrap(),
            "return 2"
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        assert_eq!(crate::packages::list(&dir).unwrap().len(), 1);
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
}
