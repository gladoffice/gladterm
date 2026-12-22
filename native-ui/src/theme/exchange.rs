//! Read and write the theme files of other apps.
mod package;
mod vscode_icons;
use super::{
    file_icons::{SUFFIX, Set},
    library::clean_name,
};
use crate::i18n::{msg, tr};
use anyhow::{Context, Result, bail, ensure};
use std::path::Path;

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
