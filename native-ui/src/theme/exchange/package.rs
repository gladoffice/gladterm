//! Read the files of an extension from its folder or its .vsix archive.
//! Only data is read. Nothing in an extension runs.
use crate::i18n::tr;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
    path::{Component, Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Protects against archives that expand without end.
const FILE_LIMIT: u64 = 16 * 1024 * 1024;
/// For all files together. A manifest can name one large file many times.
const TOTAL_LIMIT: u64 = 256 * 1024 * 1024;

enum Files {
    Folder(PathBuf),
    Archive(RefCell<ZipArchive<fs::File>>),
}

pub struct Package {
    files: Files,
    left: Cell<u64>,
}

impl Package {
    fn new(files: Files) -> Self {
        Self {
            files,
            left: TOTAL_LIMIT.into(),
        }
    }

    pub fn folder(path: &Path) -> Result<Self> {
        Ok(Self::new(Files::Folder(
            crate::platform::files::canonicalize(path)?,
        )))
    }

    pub fn archive(file: fs::File) -> Result<Self> {
        let archive = ZipArchive::new(file)?;
        ensure!(
            archive.index_for_name("extension/package.json").is_some(),
            tr("Choose a .vsix file or an extension folder with package.json.")
        );
        Ok(Self::new(Files::Archive(archive.into())))
    }

    /// Read a file named relative to another one. Links cannot leave the package.
    pub fn read(&self, base: &str, name: &str) -> Result<(String, Vec<u8>)> {
        let mut path = PathBuf::new();
        for part in Path::new(base)
            .parent()
            .into_iter()
            .flat_map(Path::components)
            .chain(Path::new(name).components())
        {
            match part {
                Component::Normal(part) => path.push(part),
                Component::CurDir | Component::RootDir => {}
                _ => ensure!(path.pop(), "{name}"),
            }
        }
        let name = path.to_string_lossy().replace('\\', "/");
        let mut bytes = Vec::new();
        let limit = self.left.get().min(FILE_LIMIT);
        match &self.files {
            Files::Folder(root) => {
                let file = crate::platform::files::canonicalize(&root.join(&path))
                    .with_context(|| name.clone())?;
                ensure!(file.starts_with(root), "{name}");
                fs::File::open(file)?
                    .take(limit + 1)
                    .read_to_end(&mut bytes)?;
            }
            Files::Archive(archive) => {
                archive
                    .borrow_mut()
                    .by_name(&format!("extension/{name}"))
                    .with_context(|| name.clone())?
                    .take(limit + 1)
                    .read_to_end(&mut bytes)?;
            }
        }
        let size = bytes.len() as u64;
        self.left.set(self.left.get().saturating_sub(size));
        ensure!(size <= limit, "{name}");
        Ok((name, bytes))
    }

    /// The name of a file in an unpacked extension.
    pub fn relative(&self, path: &Path) -> Option<String> {
        let Files::Folder(root) = &self.files else {
            return None;
        };
        let path = crate::platform::files::canonicalize(path).ok()?;
        Some(path.strip_prefix(root).ok()?.to_string_lossy().into_owned())
    }

    pub fn json(&self, base: &str, name: &str) -> Result<(String, Value)> {
        let (name, bytes) = self.read(base, name)?;
        let value = super::json(&bytes).with_context(|| name.clone())?;
        Ok((name, value))
    }

    /// The themes an extension offers: display name, path and window style.
    pub fn themes(&self, kind: &str) -> Result<Vec<(String, String, String)>> {
        let (_, manifest) = self.json("", "package.json")?;
        let labels = self.json("", "package.nls.json").ok().map(|v| v.1);
        let Some(list) = manifest["contributes"][kind].as_array() else {
            return Ok(Vec::new());
        };
        Ok(list
            .iter()
            .take(super::THEMES)
            .filter_map(|theme| {
                let path = theme["path"].as_str()?;
                let label = theme["label"].as_str().or_else(|| theme["id"].as_str())?;
                let key = label.strip_prefix('%').and_then(|l| l.strip_suffix('%'));
                let label = match (key, &labels) {
                    (Some(key), Some(labels)) => labels[key]
                        .as_str()
                        .or_else(|| labels[key]["message"].as_str())
                        .unwrap_or(key),
                    _ => label,
                };
                let style = theme["uiTheme"].as_str().unwrap_or("vs-dark");
                Some((label.to_owned(), path.to_owned(), style.to_owned()))
            })
            .collect())
    }
}

/// Write an extension that VS Code can install with "Install from VSIX".
/// `kind` keeps the colors and the icons of one name apart.
pub fn vsix(
    name: &str,
    kind: &str,
    contributes: Value,
    files: &BTreeMap<String, String>,
) -> Result<Vec<u8>> {
    let id: String = name
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let id = if id.is_empty() { "theme" } else { &id };
    // An installed extension replaces another one with its ID. The ID cannot
    // hold every name, so tell similar names apart by their hash.
    let hash = blake3::hash(name.as_bytes()).to_hex();
    let id = format!("{id}-{kind}-{}", &hash[..8]);
    let title = name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    let manifest = serde_json::json!({
        "name": id, "displayName": name, "publisher": "gladterm", "version": "1.0.0",
        "engines": { "vscode": "^1.60.0" }, "categories": ["Themes"], "contributes": contributes,
    });
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, text: &str| -> Result<()> {
        zip.start_file(name, SimpleFileOptions::default())?;
        Ok(zip.write_all(text.as_bytes())?)
    };
    add(
        "[Content_Types].xml",
        r#"<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension=".json" ContentType="application/json"/><Default Extension=".svg" ContentType="image/svg+xml"/><Default Extension=".vsixmanifest" ContentType="text/xml"/></Types>"#,
    )?;
    add(
        "extension.vsixmanifest",
        &format!(
            r#"<?xml version="1.0" encoding="utf-8"?><PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011"><Metadata><Identity Language="en-US" Id="{id}" Version="1.0.0" Publisher="gladterm"/><DisplayName>{title}</DisplayName><Description xml:space="preserve">Exported from GladTerm</Description><Categories>Themes</Categories><Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="^1.60.0"/></Properties></Metadata><Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation><Dependencies/><Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/></Assets></PackageManifest>"#
        ),
    )?;
    add(
        "extension/package.json",
        &serde_json::to_string_pretty(&manifest)?,
    )?;
    for (path, text) in files {
        add(&format!("extension/{path}"), text)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Open an extension from its archive, its folder or a file inside the folder.
pub fn open(path: &Path) -> Result<Package> {
    if path.is_file() {
        let mut file = fs::File::open(path)?;
        let mut start = [0; 2];
        if file.read_exact(&mut start).is_ok() && &start == b"PK" {
            return Package::archive(fs::File::open(path)?);
        }
    }
    let root = path
        .ancestors()
        .take(5)
        .find(|p| p.join("package.json").is_file());
    match root {
        Some(root) => Package::folder(root),
        None => bail!(tr(
            "Choose a .vsix file or an extension folder with package.json."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_name_and_kind_has_its_own_extension_id() {
        let id = |name: &str, kind: &str| {
            let file = tempfile::NamedTempFile::new().unwrap();
            fs::write(
                &file,
                vsix(name, kind, Value::Null, &BTreeMap::new()).unwrap(),
            )
            .unwrap();
            let (_, manifest) = open(file.path()).unwrap().json("", "package.json").unwrap();
            manifest["name"].as_str().unwrap().to_owned()
        };
        let colors = id("Catppuccin", "colors");
        assert!(colors.starts_with("catppuccin-colors-"));
        assert_eq!(colors, id("Catppuccin", "colors"));
        let ids = [
            colors,
            id("Catppuccin", "icons"),
            id("夜", "colors"),
            id("朝", "colors"),
        ];
        assert_eq!(
            ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
            4
        );
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '-';
        assert!(ids.iter().all(|id| id.chars().all(valid)));
    }

    #[test]
    fn repeated_reads_of_one_file_have_a_limit() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let icons = BTreeMap::from([("a.svg".to_owned(), " ".repeat(FILE_LIMIT as usize))]);
        fs::write(&file, vsix("A", "icons", Value::Null, &icons).unwrap()).unwrap();
        let package = open(file.path()).unwrap();
        let reads = (0..100).filter(|_| package.read("", "a.svg").is_ok());
        assert_eq!(reads.count() as u64, TOTAL_LIMIT / FILE_LIMIT);
    }
}
