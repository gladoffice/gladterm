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
use std::{io::Read, path::Path};
use terminals::App;

/// VS Code allows comments and trailing commas in its JSON files.
fn json(bytes: &[u8]) -> Result<serde_json::Value> {
    let text = std::str::from_utf8(bytes)?.trim_start_matches('\u{feff}');
    Ok(serde_json::from_str(text).or_else(|_| json5::from_str(text))?)
}

/// An extension can offer several icon themes.
pub fn read_icons(path: &Path) -> Result<Vec<Set>> {
    ensure!(path.is_absolute(), tr("Enter an absolute file path."));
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

/// The file name selects the format.
pub fn write_icons(set: &Set, path: &Path, replace: bool) -> Result<()> {
    let name = path.to_string_lossy();
    let bytes = if name.ends_with(SUFFIX) {
        set.text().as_bytes().to_vec()
    } else if name.ends_with(".vsix") {
        vscode_icons::write(set)?
    } else {
        bail!(msg(
            "Use a file name ending in {}.",
            &[&format!("{SUFFIX} / .vsix")]
        ));
    };
    ensure!(path.is_absolute(), tr("Enter an absolute file path."));
    super::write(path, &bytes, replace)
}

/// A theme to import. Files from other apps often hold only one mode.
pub struct Import {
    pub name: String,
    /// The dark colors, then the light ones.
    pub modes: [Option<Parts>; 2],
}

/// Detect the format from the content. Many apps share a file extension.
pub fn read_colors(path: &Path) -> Result<Vec<Import>> {
    ensure!(path.is_absolute(), tr("Enter an absolute file path."));
    if path.to_string_lossy().ends_with(THEME_SUFFIX) {
        let family = Family::read(path)?;
        return Ok(vec![Import {
            name: family.name,
            modes: [Some(family.dark), Some(family.light)],
        }]);
    }
    let halves = halves(path)?;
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
    if text.starts_with(['{', '[', '/']) {
        let value = json(text.as_bytes())?;
        return if value["themes"].is_array() {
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
            Ok(vec![editors::vscode(package, &base, &value, name, false)?])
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

    pub fn write(self, family: &Family, light: bool, path: &Path, replace: bool) -> Result<()> {
        ensure!(path.is_absolute(), tr("Enter an absolute file path."));
        let modes = [family.dark, family.light];
        let bytes = match self {
            Self::GladTerm => return family.write(path, replace),
            Self::VsCode => editors::write_vscode(&family.name, &modes)?,
            Self::Zed => editors::write_zed(&family.name, &modes)?,
            Self::Terminal(app) => {
                let terminal = family.parts(light).terminal;
                terminals::write(app, &family.name, &terminal.unwrap()).into_bytes()
            }
        };
        super::write(path, &bytes, replace)
    }
}
