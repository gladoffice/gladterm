//! Read and write the theme files of other apps.
mod editors;
mod package;
mod palette;
mod plist;
mod terminals;
mod vscode_icons;
use super::{
    file_icons::{SUFFIX, Set},
    library::{Family, Layer, Parts, SUFFIX as THEME_SUFFIX, clean_name},
};
use crate::i18n::{msg, tr};
use anyhow::{Context, Result, bail, ensure};
use palette::Half;
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::{io::Read, path::Path};
use terminals::App;

/// Far more themes than an extension offers. Settings draws a row for each.
const THEMES: usize = 1000;

/// VS Code allows comments and trailing commas in its JSON files.
fn json(bytes: &[u8]) -> Result<Value> {
    let text = std::str::from_utf8(bytes)?.trim_start_matches('\u{feff}');
    if let Ok(value) = serde_json::from_str(text) {
        return Ok(value);
    }
    Ok(Nested(128).deserialize(&mut json5::Deserializer::from_str(text))?)
}

/// Reads a value with a limited depth, as serde_json does. The json5 crate has
/// no limit, so a file of open brackets would overflow the stack.
#[derive(Clone, Copy)]
struct Nested(u8);

impl Nested {
    fn inner<E: de::Error>(self) -> Result<Self, E> {
        let depth = self.0.checked_sub(1);
        depth
            .map(Self)
            .ok_or_else(|| E::custom("recursion limit exceeded"))
    }
}

impl<'de> DeserializeSeed<'de> for Nested {
    type Value = Value;

    fn deserialize<D: de::Deserializer<'de>>(self, input: D) -> Result<Value, D::Error> {
        input.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Nested {
    type Value = Value;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let inner = self.inner()?;
        let mut list = Vec::new();
        while let Some(value) = items.next_element_seed(inner)? {
            list.push(value);
        }
        Ok(list.into())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let inner = self.inner()?;
        let mut map = serde_json::Map::new();
        while let Some(key) = items.next_key()? {
            map.insert(key, items.next_value_seed(inner)?);
        }
        Ok(map.into())
    }
}

/// An extension can offer several icon themes.
pub fn read_icons(path: &Path) -> Result<Vec<Set>> {
    ensure!(
        readable(path)?,
        tr("Choose a .vsix file or an extension folder with package.json.")
    );
    if path.to_string_lossy().ends_with(SUFFIX) {
        return Ok(vec![Set::read(path)?]);
    }
    let package = package::open(path)?;
    let mut sets = Vec::new();
    let mut error = None;
    for (name, file, _) in package.themes("iconThemes")? {
        match vscode_icons::read(&package, &file, clean_name(&name)) {
            Ok(set) => sets.push(set),
            Err(e) => {
                error.get_or_insert(e);
            }
        }
    }
    match error {
        Some(error) if sets.is_empty() => Err(error),
        _ => {
            sets.first()
                .context(tr("This extension has no file icon theme."))?;
            Ok(sets)
        }
    }
}

/// The content of a file with this name, which selects the format.
pub fn export_icons(set: &Set, path: &Path) -> Result<Vec<u8>> {
    ensure!(path.is_absolute(), tr("Enter an absolute file path."));
    let name = path.to_string_lossy();
    if name.ends_with(SUFFIX) {
        Ok(set.text().as_bytes().to_vec())
    } else if name.ends_with(".vsix") {
        vscode_icons::write(set)
    } else {
        bail!(msg(
            "Use a file name ending in {}.",
            &[&format!("{SUFFIX} / .vsix")]
        ));
    }
}

/// A theme to import. Files from other apps often hold only one mode.
pub struct Import {
    pub name: String,
    /// The dark colors, then the light ones.
    pub modes: [Option<Parts>; 2],
}

impl Import {
    /// The only mode in the file, if it has just one.
    pub fn only_light(&self) -> Option<bool> {
        match self.modes {
            [Some(_), None] => Some(false),
            [None, Some(_)] => Some(true),
            _ => None,
        }
    }
}

/// Whether this is a file or a folder. A device or a pipe can deliver data
/// without end, or none at all.
fn readable(path: &Path) -> Result<bool> {
    ensure!(path.is_absolute(), tr("Enter an absolute file path."));
    let data = path
        .metadata()
        .with_context(|| path.display().to_string())?;
    Ok(data.is_dir() || data.is_file())
}

/// Detect the format from the content. Many apps share a file extension.
pub fn read_colors(path: &Path) -> Result<Vec<Import>> {
    let pack = path.to_string_lossy().ends_with(THEME_SUFFIX);
    ensure!(
        readable(path)? && !(pack && path.metadata()?.len() > super::file_icons::LIMIT),
        tr("GladTerm found no colors it can use in this file.")
    );
    if path.to_string_lossy().ends_with(THEME_SUFFIX) {
        let family = Family::read(path)?;
        return Ok(vec![Import {
            name: family.name,
            modes: [Some(family.dark), Some(family.light)],
        }]);
    }
    let mut halves = halves(path)?;
    halves.truncate(THEMES);
    ensure!(
        !halves.is_empty(),
        tr("GladTerm found no colors it can use in this file.")
    );
    let imports = palette::pair(halves).into_iter();
    Ok(imports
        .map(|(name, modes)| Import {
            name: clean_name(&name),
            modes,
        })
        .collect())
}

fn halves(path: &Path) -> Result<Vec<Half>> {
    let manifest = path.is_dir() || path.file_name().is_some_and(|name| name == "package.json");
    let size = || path.metadata().map(|data| data.len());
    if manifest || read_start(path)? == *b"PK" {
        return editors::vscode_themes(&package::open(path)?);
    }
    ensure!(
        size()? <= super::file_icons::LIMIT,
        tr("GladTerm found no colors it can use in this file.")
    );
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    if text.starts_with('<') {
        let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
        return if text.contains("<scheme") {
            editors::jetbrains(text, &stem)
        } else if extension == "itermcolors" {
            terminals::iterm(text, &stem)
        } else {
            editors::textmate(text, &stem)
        };
    }
    // The tables of Alacritty and WezTerm start like a JSON list.
    if text.starts_with('[')
        && let Ok(halves) = terminals::toml(text, &stem)
    {
        return Ok(halves);
    }
    if text.starts_with(['{', '[', '/']) {
        let value = json(text.as_bytes())?;
        // The settings of Windows Terminal also list themes for its window.
        return if value["schemes"].is_array() {
            Ok(terminals::windows(&value))
        } else if value["themes"].is_array() {
            Ok(editors::zed(&value))
        } else if value["globals"].is_object() {
            Ok(editors::sublime(&value, &stem))
        } else if value["tokenColors"].is_array() || value["colors"].is_object() {
            // The theme may include another file from its extension.
            let package = package::open(path).ok();
            let base = package.as_ref().and_then(|package| package.relative(path));
            let name = value["name"].as_str().unwrap_or(&stem);
            let package = package.as_ref().filter(|_| base.is_some());
            let base = base.unwrap_or_default();
            Ok(vec![editors::vscode(package, &base, &value, name, None)?])
        } else {
            Ok(terminals::windows(&value))
        };
    }
    // Ghostty and Kitty files are not valid TOML.
    terminals::toml(text, &stem).or_else(|_| Ok(terminals::lines(text, &stem)))
}

fn read_start(path: &Path) -> Result<[u8; 2]> {
    let mut start = [0; 2];
    let mut file = std::fs::File::open(path).with_context(|| path.display().to_string())?;
    // Shorter files have no colors either.
    let _ = file.read(&mut start)?;
    Ok(start)
}

/// Formats for export, with the suffix of a new file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    GladTerm,
    VsCode,
    Zed,
    Terminal(App),
}

impl Format {
    const TERMINALS: [Self; 6] = [
        Self::Terminal(App::Iterm),
        Self::Terminal(App::Ghostty),
        Self::Terminal(App::Kitty),
        Self::Terminal(App::Alacritty),
        Self::Terminal(App::Wezterm),
        Self::Terminal(App::Windows),
    ];

    /// Formats that can hold a layer, or all of them.
    pub fn colors(layer: Option<Layer>) -> Vec<Self> {
        match layer {
            Some(Layer::Ui) => vec![Self::GladTerm],
            Some(Layer::Terminal) => [Self::GladTerm, Self::VsCode, Self::Zed]
                .into_iter()
                .chain(Self::TERMINALS)
                .collect(),
            _ => vec![Self::GladTerm, Self::VsCode, Self::Zed],
        }
    }

    pub fn icons() -> Vec<Self> {
        vec![Self::GladTerm, Self::VsCode]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::GladTerm => "GladTerm",
            Self::VsCode => "VS Code",
            Self::Zed => "Zed",
            Self::Terminal(App::Iterm) => "iTerm2",
            Self::Terminal(App::Ghostty) => "Ghostty",
            Self::Terminal(App::Kitty) => "Kitty",
            Self::Terminal(App::Alacritty) => "Alacritty",
            Self::Terminal(App::Wezterm) => "WezTerm",
            Self::Terminal(App::Windows) => "Windows Terminal",
        }
    }

    pub fn suffix(self, icons: bool) -> &'static str {
        match self {
            Self::GladTerm if icons => SUFFIX,
            Self::GladTerm => THEME_SUFFIX,
            Self::VsCode => ".vsix",
            Self::Zed | Self::Terminal(App::Windows) => ".json",
            Self::Terminal(App::Iterm) => ".itermcolors",
            Self::Terminal(App::Ghostty) => "",
            Self::Terminal(App::Kitty) => ".conf",
            Self::Terminal(App::Alacritty | App::Wezterm) => ".toml",
        }
    }

    /// Terminal files hold one mode, the one Settings shows.
    pub fn single_mode(self) -> bool {
        matches!(self, Self::Terminal(_))
    }

    /// The content of a file with this name.
    pub fn export(self, family: &Family, light: bool, path: &Path) -> Result<Vec<u8>> {
        ensure!(path.is_absolute(), tr("Enter an absolute file path."));
        let modes = [family.dark, family.light];
        Ok(match self {
            Self::GladTerm => family.export(path)?,
            Self::VsCode => editors::write_vscode(&family.name, &modes)?,
            Self::Zed => editors::write_zed(&family.name, &modes)?,
            Self::Terminal(app) => {
                let terminal = family.parts(light).terminal;
                terminals::write(app, &family.name, &terminal.unwrap()).into_bytes()
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_canceled_export_and_one_without_a_file_name_write_nothing() {
        let dir = crate::platform::files::tempdir().unwrap();
        let path = dir.path().join("Colors.json");
        std::fs::write(&path, "before").unwrap();
        crate::theme::write_if(&path, b"after", true, || Ok(false)).unwrap_err();
        assert_eq!(std::fs::read(&path).unwrap(), b"before");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        crate::theme::write_if(&path, b"after", true, || Ok(true)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"after");
        let root = dir.path().ancestors().last().unwrap();
        crate::theme::write(root, b"after", true).unwrap_err();
    }

    #[test]
    fn json_with_comments_keeps_its_values_and_a_limited_depth() {
        let text = r##"{ // Comment
            "a": [1, -2, 0.5, true, null, "#fff",], 'b': {"c": "\u4e2d",},
        }"##;
        let expected = serde_json::json!({
            "a": [1, -2, 0.5, true, null, "#fff"], "b": { "c": "\u{4e2d}" },
        });
        assert_eq!(json(text.as_bytes()).unwrap(), expected);
        for open in ["[", "{\"a\":"] {
            assert!(json(open.repeat(1_000_000).as_bytes()).is_err());
        }
    }

    #[test]
    fn windows_terminal_settings_offer_their_schemes() {
        let mut scheme = serde_json::json!({
            "name": "Mine", "background": "#000000", "foreground": "#ffffff",
        });
        for name in [
            "black", "red", "green", "yellow", "blue", "purple", "cyan", "white",
        ] {
            scheme[name] = "#123456".into();
        }
        let settings = serde_json::json!({ "profiles": {}, "schemes": [scheme], "themes": [] });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, settings.to_string()).unwrap();
        let themes = read_colors(&path).unwrap();
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].name, "Mine");
    }

    #[test]
    fn terminal_only_exports_keep_both_modes_and_only_terminal_colors() {
        let dir = tempfile::tempdir().unwrap();
        let family =
            crate::theme::Preferences::default().export("Mine".into(), Some(Layer::Terminal));
        for format in [Format::VsCode, Format::Zed] {
            let path = dir.path().join(format!("terminal{}", format.suffix(false)));
            std::fs::write(&path, format.export(&family, false, &path).unwrap()).unwrap();
            let themes = read_colors(&path).unwrap();
            assert_eq!(themes.len(), 1);
            for (parts, original) in themes[0].modes.iter().zip([family.dark, family.light]) {
                let parts = parts.unwrap();
                assert!(parts.ui.is_none() && parts.editor.is_none(), "{format:?}");
                assert_eq!(
                    parts.terminal.unwrap().ansi,
                    original.terminal.unwrap().ansi
                );
            }
        }
    }

    #[test]
    fn exported_terminal_files_are_recognized() {
        let dir = tempfile::tempdir().unwrap();
        let family = super::super::library::builtin("github").unwrap();
        for format in Format::TERMINALS {
            let path = dir.path().join(format!("theme{}", format.suffix(false)));
            crate::theme::write(&path, &format.export(family, false, &path).unwrap(), true)
                .unwrap();
            let themes = read_colors(&path).unwrap();
            assert_eq!(themes.len(), 1, "{format:?}");
            let terminal = themes[0].modes[0].unwrap().terminal.unwrap();
            assert_eq!(
                terminal.ansi,
                family.dark.terminal.unwrap().ansi,
                "{format:?}"
            );
        }
    }

    #[test]
    fn exported_themes_come_back_as_one_pair_with_their_name() {
        let dir = tempfile::tempdir().unwrap();
        for (id, family) in super::super::library::BUILTINS.iter() {
            if !family.has(Layer::Terminal) {
                continue;
            }
            for format in [Format::VsCode, Format::Zed] {
                let path = dir.path().join(format!("{id}{}", format.suffix(false)));
                crate::theme::write(&path, &format.export(family, false, &path).unwrap(), false)
                    .unwrap();
                let themes = read_colors(&path).unwrap();
                assert_eq!(themes.len(), 1, "{id} {format:?}");
                assert_eq!(themes[0].name, family.name);
                assert!(themes[0].modes.iter().all(Option::is_some));
            }
        }
    }
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_imports() {
    use crate::platform::mutations::bytes;
    let dir = tempfile::tempdir().unwrap();
    let plist = "<plist><dict><key>settings</key><array><dict><key>settings</key><dict><key>background</key><string>#123456</string></dict></dict></array></dict></plist>";
    let sublime =
        r##"{"variables":{"bg":"hsl(210, 50%, 60%)"},"globals":{"background":"var(bg)"}}"##;
    let jetbrains =
        r#"<scheme name="B"><colors><option name="CARET_COLOR" value="ff"/></colors></scheme>"#;
    let mut colors = vec![
        ("tmTheme".into(), plist.into()),
        ("sublime".into(), sublime.into()),
        ("icls".into(), jetbrains.into()),
    ];
    let family = super::library::builtin("github").unwrap();
    for format in Format::colors(Some(Layer::Terminal)) {
        let name = format!("{format:?}{}", format.suffix(false));
        let path = dir.path().join(&name);
        crate::theme::write(&path, &format.export(family, false, &path).unwrap(), true).unwrap();
        colors.push((name, std::fs::read(path).unwrap()));
    }
    for (name, seed) in colors {
        let path = dir.path().join(name);
        bytes(&seed, |data| {
            std::fs::write(&path, data).unwrap();
            let themes = read_colors(&path);
            let count = themes.map_or(0, |themes| themes.len());
            assert!(count <= THEMES && (data != seed || count > 0), "{path:?}");
        });
    }

    let icons = "GladTerm file icons 1\nMine\n[files]\n\tf\n[extensions]\n[folders]\n[expanded]\n[icons]\nf\t<svg/>\n";
    let path = dir.path().join("Mine.gladicons");
    std::fs::write(&path, icons).unwrap();
    let set = &read_icons(&path).unwrap()[0];
    let vsix = vscode_icons::write(set).unwrap();
    for (name, seed) in [("Mine.gladicons", icons.as_bytes()), ("Mine.vsix", &vsix)] {
        let path = dir.path().join(name);
        bytes(seed, |data| {
            std::fs::write(&path, data).unwrap();
            let sets = read_icons(&path);
            assert!(data != seed || sets.is_ok(), "{name}");
            for set in sets.into_iter().flatten() {
                if let Some(icon) = set.lookup(Path::new("x.rs"), false, false, false) {
                    assert!(set.icons().any(|(key, _)| key == icon));
                }
            }
        });
    }
}
