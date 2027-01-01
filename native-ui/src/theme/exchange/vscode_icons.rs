//! Convert VS Code file icon themes in both directions.
use super::package::{Package, vsix};
use crate::i18n::tr;
use crate::theme::file_icons::{LIMIT, Set, Table, language_files};
use anyhow::{Result, ensure};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const TABLES: [(&str, &str); 4] = [
    ("fileNames", "file"),
    ("fileExtensions", ""),
    ("folderNames", "folder"),
    ("folderNamesExpanded", "folderExpanded"),
];

/// Icon names repeat for every file of a language, so a huge one would fill the memory.
fn icon_name(value: &Value) -> Option<&str> {
    value.as_str().filter(|name| name.len() <= 256)
}

fn rules(theme: &Value) -> [BTreeMap<String, String>; 4] {
    let mut tables = TABLES.map(|(section, default)| {
        let mut table: BTreeMap<_, _> = theme[section]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.to_lowercase(), icon_name(v)?.to_owned())))
            .collect();
        if let Some(icon) = icon_name(&theme[default]) {
            table.insert(String::new(), icon.to_owned());
        }
        table
    });
    for (language, icon) in theme["languageIds"].as_object().into_iter().flatten() {
        let Some(icon) = icon_name(icon) else {
            continue;
        };
        for name in language_files(language) {
            // Names and extensions in the theme win over its languages.
            let (table, key) = match name.strip_prefix('.') {
                Some(extension) => (1, extension),
                None => (0, name),
            };
            tables[table]
                .entry(key.to_owned())
                .or_insert_with(|| icon.to_owned());
        }
    }
    tables
}

pub fn read(package: &Package, path: &str, name: String) -> Result<Set> {
    let (base, theme) = package.json("", path)?;
    let mut icons = BTreeMap::new();
    let mut size = 0;
    for (key, icon) in theme["iconDefinitions"].as_object().into_iter().flatten() {
        // Themes list a few files they do not ship. Leave those rules out.
        if let Some(file) = icon["iconPath"].as_str()
            && file.to_ascii_lowercase().ends_with(".svg")
            && let Ok((_, bytes)) = package.read(&base, file)
            && let Ok(svg) = String::from_utf8(bytes)
            && svg.contains("<svg")
            && !svg.contains("<image")
            && !key.contains(['\t', '\n', '\r'])
        {
            size += svg.len() as u64;
            ensure!(size <= LIMIT, tr("This icon theme is too large."));
            icons.insert(key.clone(), svg.trim_start_matches('\u{feff}').to_owned());
        }
    }
    let mut tables = rules(&theme).map(|table| -> Table {
        let pair = |(key, icon): (_, String)| (key, [icon.clone(), icon]);
        table.into_iter().map(pair).collect()
    });
    for (table, light) in tables.iter_mut().zip(rules(&theme["light"])) {
        for (key, bright) in light {
            // Without a dark icon, only Light has this rule.
            let pair = table.entry(key).or_default();
            pair[1] = bright;
        }
    }
    let set = Set::build(name, tables, &icons);
    // Set::read refuses a larger file at the next start.
    ensure!(
        set.text().len() as u64 <= LIMIT,
        tr("This icon theme is too large.")
    );
    ensure!(
        set.icons().next().is_some(),
        tr(
            "This icon theme draws its icons with a font or bitmaps. Choose a theme with SVG icons."
        )
    );
    Ok(set)
}

pub fn write(set: &Set) -> Result<Vec<u8>> {
    let mut theme = Map::new();
    let mut light = Map::new();
    for ((section, default), table) in TABLES.iter().zip(set.tables()) {
        let (mut dark_names, mut light_names) = (Map::new(), Map::new());
        for (key, [dark, bright]) in table {
            if key.is_empty() {
                if bright != dark {
                    light.insert((*default).into(), bright.into());
                }
                if !dark.is_empty() {
                    theme.insert((*default).into(), dark.into());
                }
            } else {
                if bright != dark {
                    light_names.insert(key.clone(), bright.into());
                }
                if !dark.is_empty() {
                    dark_names.insert(key, dark.into());
                }
            }
        }
        theme.insert((*section).into(), dark_names.into());
        light.insert((*section).into(), light_names.into());
    }
    let mut files = BTreeMap::new();
    let mut definitions = Map::new();
    for (i, (icon, svg)) in set.icons().enumerate() {
        // Icon names can hold characters that are not valid in a file name.
        definitions.insert(
            icon.into(),
            json!({ "iconPath": format!("./icons/{i}.svg") }),
        );
        files.insert(format!("icons/{i}.svg"), svg.to_owned());
    }
    theme.insert("iconDefinitions".into(), definitions.into());
    theme.insert("light".into(), light.into());
    files.insert("theme.json".into(), serde_json::to_string(&theme)?);
    vsix(
        &set.name,
        "icons",
        json!({ "iconThemes": [{ "id": "gladterm-icons", "label": set.name, "path": "./theme.json" }] }),
        &files,
    )
}

#[cfg(test)]
mod tests {
    use super::super::package::open;
    use super::*;

    #[test]
    fn bundled_icons_survive_a_vsix_round_trip() {
        for id in ["material", "seti"] {
            let set = Set::load(id).unwrap();
            let file = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(&file, write(&set).unwrap()).unwrap();
            let package = open(file.path()).unwrap();
            let (name, path, _) = package.themes("iconThemes").unwrap().remove(0);
            assert_eq!(read(&package, &path, name).unwrap(), set);
        }
    }

    #[test]
    fn extension_folders_use_languages_light_icons_and_stay_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("theme");
        std::fs::create_dir_all(root.join("icons")).unwrap();
        std::fs::write(dir.path().join("secret.svg"), "<svg id='secret'/>").unwrap();
        for name in ["file", "rust", "rust_light"] {
            std::fs::write(
                root.join(format!("icons/{name}.svg")),
                format!("<svg id='{name}'/>\n"),
            )
            .unwrap();
        }
        let theme = r##"{ // Comments and trailing commas are common in VS Code themes.
            "iconDefinitions": {
                "f": {"iconPath": "../icons/file.svg"}, "r": {"iconPath": "../icons/rust.svg"},
                "l": {"iconPath": "../icons/rust_light.svg"}, "x": {"iconPath": "../../secret.svg"},
                "font": {"fontCharacter": "\\E001"},
            },
            "file": "f", "languageIds": {"rust": "r"}, "fileExtensions": {"TXT": "x", "c": "font"},
            "light": {"fileExtensions": {"rs": "l"}},
        }"##;
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(root.join("src/icons.json"), theme).unwrap();
        std::fs::write(
            root.join("package.json"),
            r#"{"contributes":{"iconThemes":[{"id":"a","label":"%name%","path":"./src/icons.json"}]}}"#,
        )
        .unwrap();
        std::fs::write(root.join("package.nls.json"), r#"{"name":"My icons"}"#).unwrap();
        let package = open(&root.join("src/icons.json")).unwrap();
        let (name, path, _) = package.themes("iconThemes").unwrap().remove(0);
        assert_eq!(name, "My icons");
        let set = read(&package, &path, name).unwrap();
        let icon = |file: &str, light| {
            let name = set.lookup(file.as_ref(), false, false, light).unwrap();
            set.svg(name).unwrap()
        };
        assert_eq!(icon("main.rs", false), "<svg id='rust'/>");
        assert_eq!(icon("main.rs", true), "<svg id='rust_light'/>");
        assert_eq!(icon("a.txt", false), "<svg id='file'/>");
        assert_eq!(icon("a.c", false), "<svg id='file'/>");
        assert!(!set.text().contains("secret"));
    }

    #[test]
    fn rules_only_for_light_mode_change_nothing_in_dark_mode() {
        let dir = tempfile::tempdir().unwrap();
        let mut definitions = Map::new();
        for icon in ["file", "toml", "closed", "open", "light"] {
            let name = format!("{icon}.svg");
            std::fs::write(dir.path().join(&name), format!("<svg id='{icon}'/>")).unwrap();
            definitions.insert(icon.into(), json!({ "iconPath": name }));
        }
        let mut theme = json!({
            "file": "file", "folder": "closed", "folderExpanded": "open",
            "fileExtensions": {"toml": "toml"}, "fileNames": {".rs": "toml"},
        });
        theme["iconDefinitions"] = definitions.into();
        let manifest = json!({"contributes": {"iconThemes": [{"id": "a", "path": "a.json"}]}});
        std::fs::write(dir.path().join("package.json"), manifest.to_string()).unwrap();
        let import = |theme: &Value| {
            let path = dir.path().join("a.json");
            std::fs::write(&path, theme.to_string()).unwrap();
            let package = open(&path).unwrap();
            let (name, path, _) = package.themes("iconThemes").unwrap().remove(0);
            read(&package, &path, name).unwrap()
        };
        let before = import(&theme);
        theme["light"] = json!({
            "fileExtensions": {"rs": "light", "lock.toml": "light", "md": "missing"},
            "fileNames": {"cargo.toml": "light"},
            "folderNames": {"src": "light"}, "folderNamesExpanded": {"docs": "light"},
        });
        let after = import(&theme);
        for (path, folder, open, bright) in [
            ("main.rs", false, false, "light"),
            ("a.lock.toml", false, false, "light"),
            ("a.toml", false, false, "toml"),
            ("Cargo.toml", false, false, "light"),
            ("a.md", false, false, "file"),
            ("src", true, false, "light"),
            ("src", true, true, "light"),
            ("docs", true, false, "closed"),
            ("docs", true, true, "light"),
            ("other", true, true, "open"),
        ] {
            let icon = |set: &Set, light| {
                let icon = set.lookup(path.as_ref(), folder, open, light);
                icon.unwrap().to_owned()
            };
            assert_eq!(icon(&after, true), bright, "{path}");
            assert_eq!(icon(&after, false), icon(&before, false), "{path}");
        }
        // Also when a theme has no icon at all for other files.
        theme.as_object_mut().unwrap().remove("file");
        let set = import(&theme);
        let icon = |light| set.lookup("main.rs".as_ref(), false, false, light);
        assert_eq!((icon(true), icon(false)), (Some("light"), None));
        // The file of the theme and an export keep such rules.
        let file = dir.path().join("a.gladicons");
        std::fs::write(&file, set.text()).unwrap();
        assert_eq!(Set::read(&file).unwrap(), set);
        let file = dir.path().join("a.vsix");
        std::fs::write(&file, write(&set).unwrap()).unwrap();
        let package = open(&file).unwrap();
        let (name, path, _) = package.themes("iconThemes").unwrap().remove(0);
        assert_eq!(read(&package, &path, name).unwrap(), set);
    }
}
