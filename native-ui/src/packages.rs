//! Plugins in folders: `plugins/ID/` with `plugin.toml`, `main.lua` and images.
//! Lua returns a tree of a few node kinds, which a thread checks and the window
//! draws. Nothing starts until a plugin is on and one of its places is visible.
mod events;
mod host;
pub(crate) mod installer;
mod saved;
mod tree;
mod worker;
pub(crate) use host::{
    Ended, Seen, State, above_message, allowed, badge, composer, corner, dock, docked, drew,
    enabled, install, installed, offers_tab, owns, part, reload, replacer, revision, state, stop,
    strip, strip_height, sync, tab, toolbar,
};
pub(crate) use host::{Tips, tips};

use crate::{
    platform::files::{open_no_follow, with_project_file},
    plugin_paths,
    worker::{caption, valid_id},
};
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

/// The only version of the interface so far. It can still change.
const API: i64 = 0;
const FILES: usize = 256;
const FOLDERS: usize = 4;
const MANIFEST: u64 = 16 * 1024;

/// Where a plugin can draw.
#[derive(Clone, Copy, Debug, Deserialize, Hash, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Place {
    Dock,
    /// Above the message box of Chat.
    Composer,
    /// In the status bar of a pane.
    Status,
    Tab,
    Toolbar,
    Strip,
    Corner,
    // The rest are parts of GladTerm that a plugin can draw instead.
    EmptyWindow,
    ChatWelcome,
    /// The mark and the title of a tab.
    TabContent,
    /// The left of the status bar while it has no message.
    StatusContent,
}

impl Place {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Dock => "dock",
            Self::Composer => "composer",
            Self::Status => "status",
            Self::Tab => "tab",
            Self::Toolbar => "toolbar",
            Self::Strip => "strip",
            Self::Corner => "corner",
            Self::EmptyWindow => "empty-window",
            Self::ChatWelcome => "chat-welcome",
            Self::TabContent => "tab-content",
            Self::StatusContent => "status-content",
        }
    }

    /// Whether a plugin draws here instead of GladTerm and not beside it.
    fn is_part(self) -> bool {
        matches!(
            self,
            Self::EmptyWindow | Self::ChatWelcome | Self::TabContent | Self::StatusContent
        )
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: String,
    name: String,
    version: String,
    #[serde(rename = "api")]
    _api: i64,
    #[serde(default)]
    places: Vec<Place>,
    #[serde(default)]
    replaces: Vec<Place>,
    refresh: Option<std::num::NonZeroU32>,
    #[serde(default)]
    themes: Vec<String>,
    #[serde(default)]
    events: Vec<events::Kind>,
}

/// A checked folder. This runs nothing.
#[derive(Clone, Debug)]
pub(crate) struct Package {
    pub folder: PathBuf,
    pub name: String,
    pub version: String,
    pub places: Vec<Place>,
    /// The parts of the window that it draws instead of GladTerm.
    pub replaces: Vec<Place>,
    refresh: Option<std::time::Duration>,
    pub themes: Vec<String>,
    /// What it hears about while one of its places is visible.
    pub events: Vec<events::Kind>,
    /// Relative paths with slashes, sorted. A tree can name only these.
    pub files: Vec<String>,
}

pub(crate) type Found = (String, Result<Package, String>);

/// The folders below `plugins/`, on or off, with what is wrong with them. Each ID
/// in `on` is there too, because its folder can be gone.
pub(crate) fn discover(on: &[String]) -> io::Result<Vec<Found>> {
    list(&plugin_paths::directory()?, on)
}

fn list(directory: &Path, on: &[String]) -> io::Result<Vec<Found>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => Some(entries),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut found: Vec<Found> = Vec::new();
    for entry in entries.into_iter().flatten() {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Chat adapters are files. An editor or Git can keep a hidden folder here.
        if name.starts_with('.') || entry.file_type()?.is_file() {
            continue;
        }
        let package = open(directory, &name);
        found.push((name, package));
    }
    for id in on {
        if !found.iter().any(|(name, _)| name == id) {
            found.push((id.clone(), open(directory, id)));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

/// Read and check the plugin with this ID.
fn open(directory: &Path, id: &str) -> Result<Package, String> {
    if !valid_id(id) {
        return Err("Name the folder with 1-32 ASCII letters, digits, - or _".into());
    }
    portable(id)?;
    inspect(directory.join(id), id)
}

fn real_folder(folder: &Path) -> Result<(), String> {
    let kind = folder.symlink_metadata().map_err(|e| e.to_string())?;
    if !kind.is_dir() {
        return Err("Use a folder, not a link".into());
    }
    Ok(())
}

/// The files of any copy, whatever its manifest says.
fn file_names(folder: &Path) -> Result<Vec<String>, String> {
    real_folder(folder)?;
    let mut files = Vec::new();
    let mut folders = FILES;
    walk(folder, "", FOLDERS, &mut folders, &mut files)?;
    files.sort_unstable();
    Ok(files)
}

fn inspect(folder: PathBuf, id: &str) -> Result<Package, String> {
    let files = file_names(&folder)?;
    for needed in ["plugin.toml", "main.lua"] {
        if !files.iter().any(|file| file == needed) {
            return Err(format!("{needed} is missing"));
        }
    }
    let text = read(&folder, "plugin.toml", MANIFEST)?;
    let text = String::from_utf8(text).map_err(|_| "Save plugin.toml as UTF-8")?;
    let manifest = parse(&text, id)?;
    for (i, theme) in manifest.themes.iter().enumerate() {
        if files.binary_search(theme).is_err() || manifest.themes[..i].contains(theme) {
            return Err(
                crate::i18n::tr("List each theme once using a file in this plugin.").into(),
            );
        }
    }
    Ok(Package {
        folder,
        name: manifest.name,
        version: manifest.version,
        places: manifest.places,
        replaces: manifest.replaces,
        refresh: manifest
            .refresh
            .map(|s| std::time::Duration::from_secs(s.get().into())),
        themes: manifest.themes,
        events: manifest.events,
        files,
    })
}

fn parse(text: &str, folder: &str) -> Result<Manifest, String> {
    let wrong = |e: toml::de::Error| format!("plugin.toml: {}", e.message());
    let table: toml::Table = text.parse().map_err(wrong)?;
    // Another version can have other fields, so look at this first.
    match table.get("api").and_then(toml::Value::as_integer) {
        Some(API) => {}
        Some(api) => return Err(format!("This GladTerm knows api = {API}, not {api}")),
        None => return Err(format!("Set api = {API} in plugin.toml")),
    }
    let manifest: Manifest = table.try_into().map_err(wrong)?;
    if manifest.id != folder {
        return Err(format!("Set id to the name of the folder, {folder:?}"));
    }
    if !caption(&manifest.name, 48) || !caption(&manifest.version, 32) {
        return Err("Set a short name and version".into());
    }
    let (places, parts) = (&manifest.places, &manifest.replaces);
    let twice = |list: &[Place]| (1..list.len()).any(|i| list[..i].contains(&list[i]));
    if places.is_empty() && parts.is_empty() || twice(places) || twice(parts) {
        return Err("Name each place once, and at least one".into());
    }
    if let Some(part) = places.iter().find(|place| place.is_part()) {
        return Err(format!("Name {} in replaces", part.name()));
    }
    if let Some(place) = parts.iter().find(|place| !place.is_part()) {
        return Err(format!("A plugin cannot replace {}", place.name()));
    }
    let events = &manifest.events;
    if (1..events.len()).any(|i| events[..i].contains(&events[i])) {
        return Err("Name each event once".into());
    }
    Ok(manifest)
}

fn walk(
    folder: &Path,
    prefix: &str,
    levels: usize,
    folders: &mut usize,
    files: &mut Vec<String>,
) -> Result<(), String> {
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let name = name.to_str().ok_or("Use UTF-8 file names")?;
        portable(name)?;
        let path = format!("{prefix}{name}");
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            if levels == 0 {
                return Err(format!("Use at most {FOLDERS} levels of folders"));
            }
            if *folders == 0 {
                return Err(crate::i18n::tr("Use at most 256 subfolders.").into());
            }
            *folders -= 1;
            walk(
                &entry.path(),
                &format!("{path}/"),
                levels - 1,
                folders,
                files,
            )?;
        } else if !kind.is_file() {
            return Err(format!("{path} is a link or no regular file"));
        } else if files.len() == FILES {
            return Err(format!("Use at most {FILES} files"));
        } else {
            files.push(path);
        }
    }
    Ok(())
}

/// The same package has to work on every system, so refuse everywhere what one
/// of them cannot store.
fn portable(name: &str) -> Result<(), String> {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let upper = stem.to_ascii_uppercase();
    let device = matches!(
        &*upper,
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|port| {
        let number = upper.strip_prefix(port);
        number.is_some_and(|n| {
            let mut chars = n.chars();
            matches!(chars.next(), Some('0'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
        })
    });
    let wrong = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    if device
        || name.len() > 255
        || !caption(name, 255)
        || name.contains(wrong)
        || name.ends_with([' ', '.'])
    {
        return Err(format!("Rename {name:?}. Windows cannot store it"));
    }
    Ok(())
}

/// Open a file from the list of a package. A folder on the way can have become a
/// link since.
fn open_file(folder: &Path, file: &str) -> io::Result<File> {
    use crate::platform::files::{Inspect, MetadataExt};
    let opened = with_project_file(folder, Path::new(file), open_no_follow)?;
    if !opened.metadata()?.is_file() || opened.info()?.nlink() != 1 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(opened)
}

fn read(folder: &Path, file: &str, most: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    open_file(folder, file)
        .and_then(|opened| opened.take(most + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Cannot read {file}: {e}"))?;
    if bytes.len() as u64 > most {
        return Err(format!("Shorten {file} to {} KiB", most / 1024));
    }
    Ok(bytes)
}

/// Import only the selected file. The theme reader can also handle directories.
pub(crate) fn theme(
    folder: &Path,
    name: &str,
) -> anyhow::Result<Vec<crate::theme::exchange::Import>> {
    let bytes = read(folder, name, 1 << 20).map_err(anyhow::Error::msg)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(Path::new(name).file_name().unwrap());
    fs::write(&path, bytes)?;
    crate::theme::exchange::read_colors(&path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "id = 'cat'\nname = 'Cat'\nversion = '1.0'\napi = 0\nplaces = ['status']\n";

    fn package(dir: &Path, manifest: &str) -> PathBuf {
        let folder = dir.join("cat");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), manifest).unwrap();
        fs::write(folder.join("main.lua"), "error('never runs')").unwrap();
        folder
    }

    #[test]
    fn a_manifest_accepts_only_what_it_knows() {
        let good = parse(GOOD, "cat").unwrap();
        assert_eq!(good.places, [Place::Status]);
        assert!(good.events.is_empty());
        for (from, to, expected) in [
            ("api = 0", "api = 1", "knows api = 0"),
            ("api = 0\n", "", "Set api"),
            ("api = 0", "api = 0\nprogram = 'sh'", "unknown field"),
            ("'status'", "'tabs'", "unknown variant"),
            ("'status'", "'status', 'status'", "once"),
            ("'status'", "", "at least one"),
            ("'cat'", "'dog'", "name of the folder"),
            ("'Cat'", "'C\\tat\u{202e}'", "short name"),
            ("name = 'Cat'\n", "", "missing field"),
            ("places = [", "places = ", "plugin.toml:"),
            ("places = ['status']\n", "", "at least one"),
            ("'status'", "'tab-content'", "in replaces"),
            (
                "api = 0",
                "api = 0\nreplaces = ['composer']",
                "cannot replace",
            ),
            (
                "api = 0",
                "api = 0\nreplaces = ['settings']",
                "unknown variant",
            ),
            (
                "api = 0",
                "api = 0\nreplaces = ['tab-content', 'tab-content']",
                "once",
            ),
            ("api = 0", "api = 0\nevents = ['click']", "needs no entry"),
            ("api = 0", "api = 0\nevents = ['key']", "unknown event"),
            (
                "api = 0",
                "api = 0\nevents = ['pane.focused', 'pane.focused']",
                "event once",
            ),
        ] {
            let error = parse(&GOOD.replacen(from, to, 1), "cat").unwrap_err();
            assert!(error.contains(expected), "{to}: {error}");
        }
    }

    #[test]
    fn a_plugin_can_replace_parts_and_need_no_place() {
        let parts = "['empty-window', 'chat-welcome', 'tab-content', 'status-content']";
        let only = GOOD.replace("places = ['status']", &format!("replaces = {parts}"));
        let manifest = parse(&only, "cat").unwrap();
        assert!(manifest.places.is_empty());
        let names: Vec<_> = manifest.replaces.iter().map(|part| part.name()).collect();
        assert_eq!(format!("{names:?}").replace('"', "'"), parts);
    }

    #[test]
    fn new_places_and_whole_seconds() {
        let all = GOOD.replace("'status'", "'tab', 'toolbar', 'strip', 'corner'");
        let manifest = parse(&format!("{all}refresh = 1"), "cat").unwrap();
        assert_eq!(manifest.refresh.unwrap().get(), 1);
        assert_eq!(
            manifest.places.iter().map(|p| p.name()).collect::<Vec<_>>(),
            ["tab", "toolbar", "strip", "corner"]
        );
        for value in ["0", "-1", "0.5", "4294967296", "'1'"] {
            assert!(parse(&format!("{all}refresh = {value}"), "cat").is_err());
        }
    }

    #[test]
    fn names_work_on_every_system() {
        for name in ["a.png", "Größe.svg", "COM10.png", "console.lua", "communal"] {
            assert!(portable(name).is_ok(), "{name}");
        }
        for name in [
            "..", ".", "", "a\\b", "/a", "a/b", "C:a", "con", "NUL.png", "com1.txt", "LPT³", "a.",
            "a ", "a\n", "aux .png", "x?",
        ] {
            assert!(portable(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn folders_are_listed_without_running_them() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        assert!(list(&missing, &[]).unwrap().is_empty());
        // One that is on stays in the list, so that someone can turn it off.
        let found = list(&missing, &["cat".into()]).unwrap();
        assert!(matches!(&found[..], [(id, Err(_))] if id == "cat"));
        let folder = package(dir.path(), GOOD);
        fs::create_dir(folder.join("img")).unwrap();
        fs::write(folder.join("img/a.png"), "").unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::create_dir(dir.path().join("bad name")).unwrap();
        fs::write(dir.path().join("length.chat.lua"), "").unwrap();
        let found = list(dir.path(), &[]).unwrap();
        let names: Vec<_> = found.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["bad name", "cat"]);
        assert!(found[0].1.is_err());
        let package = found[1].1.as_ref().unwrap();
        assert_eq!(package.files, ["img/a.png", "main.lua", "plugin.toml"]);
        assert_eq!(package.name, "Cat");
        fs::remove_file(folder.join("main.lua")).unwrap();
        assert!(open(dir.path(), "cat").unwrap_err().contains("main.lua"));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_refused_wherever_they_are() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let folder = package(dir.path(), GOOD);
        symlink(&folder, dir.path().join("dog")).unwrap();
        assert!(open(dir.path(), "dog").unwrap_err().contains("not a link"));
        symlink("/etc/hostname", folder.join("a.png")).unwrap();
        assert!(open(dir.path(), "cat").unwrap_err().contains("a.png"));
        // One that replaced a file after the check.
        assert!(read(&folder, "a.png", 100).is_err());
        assert!(read(&folder, "../cat/main.lua", 100).is_err());
        assert!(
            read(&folder, "main.lua", 4)
                .unwrap_err()
                .contains("Shorten")
        );
    }
}
