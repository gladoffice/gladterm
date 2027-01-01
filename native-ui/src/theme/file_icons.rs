//! File icon themes. A theme is sorted text, so a lookup is a binary search
//! over borrowed lines. Nothing is parsed or copied when the app starts.
use super::library::{check_name, same_file, storable, user_id};
use crate::i18n::{msg, tr};
use anyhow::{Context, Result, ensure};
use resvg::usvg;
use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const DEFAULT: &str = "material";
const BUILTINS: [(&str, &str); 4] = [
    (
        DEFAULT,
        include_str!("../../../assets/files/material.gladicons"),
    ),
    (
        "catppuccin",
        include_str!("../../../assets/files/catppuccin.gladicons"),
    ),
    (
        "symbols",
        include_str!("../../../assets/files/symbols.gladicons"),
    ),
    ("seti", include_str!("../../../assets/files/seti.gladicons")),
];
pub const SUFFIX: &str = ".gladicons";
const HEADER: &str = "GladTerm file icons 1\n";
const SECTIONS: [&str; 5] = ["files", "extensions", "folders", "expanded", "icons"];
/// Far above the largest known theme. Refuses a file that is not a theme.
pub const LIMIT: u64 = 32 * 1024 * 1024;

/// Names point to a dark icon and, when it differs, a light one. An empty dark
/// icon means that only Light has the rule.
/// The empty name holds the default icon of its table.
pub type Table = BTreeMap<String, [String; 2]>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Set {
    pub name: String,
    text: Cow<'static, str>,
    // The byte range of each section in the text.
    ranges: [(usize, usize); 5],
}

impl Set {
    fn parse(text: Cow<'static, str>) -> Option<Self> {
        let (name, _) = text.strip_prefix(HEADER)?.split_once('\n')?;
        let name = name.to_owned();
        let mut at = HEADER.len() + name.len();
        let mut starts = [(0, 0); 5];
        for (section, start) in SECTIONS.iter().zip(&mut starts) {
            let title = format!("\n[{section}]\n");
            // The title shares its first line break with the previous section.
            let found = at + text.get(at..)?.find(&title)?;
            *start = (found + 1, found + title.len());
            at = found + title.len() - 1;
        }
        let ranges = std::array::from_fn(|i| {
            let end = starts.get(i + 1).map_or(text.len(), |next| next.0);
            (starts[i].1, end)
        });
        if text.contains("<text") {
            // Read the fonts before the first icon with text is drawn.
            std::thread::spawn(crate::views::system_fonts);
        }
        Some(Self { name, text, ranges })
    }

    fn builtin(text: &'static str) -> Self {
        Self::parse(text.into()).expect("invalid bundled icons")
    }

    pub fn load(id: &str) -> Result<Self> {
        match id.strip_prefix("user:") {
            Some(name) => Self::read(&user_path(name)?),
            None => BUILTINS
                .iter()
                .find(|(key, _)| *key == id)
                .map(|(_, text)| Self::builtin(text))
                .with_context(|| msg("Theme not found: {}", &[&id])),
        }
    }

    fn section(&self, i: usize) -> &str {
        &self.text[self.ranges[i].0..self.ranges[i].1]
    }

    fn lines(&self, i: usize) -> impl Iterator<Item = (&str, &str)> {
        self.section(i)
            .lines()
            .filter_map(|line| line.split_once('\t'))
    }

    /// Accept a file from another person: check the order the search relies on
    /// and that every name has its artwork.
    pub fn read(path: &Path) -> Result<Self> {
        let invalid = || msg("Choose a valid icon theme: {}", &[&path.display()]);
        let info = fs::metadata(path).with_context(|| path.display().to_string())?;
        ensure!(info.is_file() && info.len() <= LIMIT, invalid());
        let text = fs::read_to_string(path).with_context(invalid)?;
        let set = Self::parse(text.into()).with_context(invalid)?;
        check_name(&set.name)?;
        for i in 0..SECTIONS.len() {
            let count = set.section(i).lines().count();
            ensure!(set.lines(i).count() == count, invalid());
            ensure!(
                set.lines(i).map(|line| line.0).is_sorted_by(|a, b| a < b),
                invalid()
            );
        }
        for i in 0..4 {
            let icons = set
                .lines(i)
                .map(|(_, icons)| icons.strip_prefix('\t').unwrap_or(icons));
            for icon in icons.flat_map(|icons| icons.split('\t')) {
                ensure!(find(set.section(4), icon).is_some(), invalid());
            }
        }
        Ok(set)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Build a theme from lookup tables and the SVG for each icon.
    pub fn build(name: String, tables: [Table; 4], icons: &BTreeMap<String, String>) -> Self {
        let mut text = format!("{HEADER}{name}\n");
        let mut used = std::collections::BTreeSet::new();
        for (section, table) in SECTIONS.iter().zip(tables) {
            text += &format!("[{section}]\n");
            for (key, pair) in table {
                let mut pair: Vec<_> = pair
                    .into_iter()
                    .filter(|icon| icon.is_empty() || icons.contains_key(icon))
                    .collect();
                pair.dedup();
                if pair.iter().any(|icon| !icon.is_empty()) && !key.contains(['\t', '\n', '\r']) {
                    text += &format!("{key}\t{}\n", pair.join("\t"));
                    used.extend(pair.into_iter().filter(|icon| !icon.is_empty()));
                }
            }
        }
        text += "[icons]\n";
        for icon in used {
            let svg = icons[&icon].split_whitespace().collect::<Vec<_>>();
            text += &format!("{icon}\t{}\n", svg.join(" "));
        }
        Self::parse(text.into()).unwrap()
    }

    pub fn tables(&self) -> [Table; 4] {
        std::array::from_fn(|i| {
            self.lines(i)
                .map(|(key, icons)| {
                    let (dark, light) = icons.split_once('\t').unwrap_or((icons, icons));
                    (key.to_owned(), [dark.to_owned(), light.to_owned()])
                })
                .collect()
        })
    }

    pub fn icons(&self) -> impl Iterator<Item = (&str, &str)> {
        self.lines(4)
    }

    /// Return the name of the icon, if the theme has one for this path.
    pub fn lookup(&self, path: &Path, is_dir: bool, expanded: bool, light: bool) -> Option<&str> {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let named = |i, key| {
            let pair = find(self.section(i), key)?;
            let (dark, bright) = pair.split_once('\t').unwrap_or((pair, pair));
            Some(if light { bright } else { dark }).filter(|icon| !icon.is_empty())
        };
        if is_dir {
            // Some themes have no open folders.
            let open = |key| expanded.then(|| named(3, key)).flatten();
            open(&name)
                .or_else(|| named(2, &name))
                .or_else(|| open(""))
                .or_else(|| named(2, ""))
        } else {
            // Prefer exact names, then the longest matching compound extension.
            named(0, &name)
                .or_else(|| {
                    name.match_indices('.')
                        .find_map(|(i, _)| named(1, &name[i + 1..]))
                })
                .or_else(|| named(0, ""))
        }
    }

    pub(super) fn svg(&self, icon: &str) -> Option<&str> {
        find(self.section(4), icon)
    }

    /// The SVG of an icon, unless it is not safe to draw.
    pub fn drawing(&self, icon: &str) -> Option<&str> {
        self.svg(icon).filter(|svg| is_safe(svg))
    }

    pub fn renamed(&self, name: &str) -> Self {
        let rest = &self.text[HEADER.len() + self.name.len()..];
        Self::parse(format!("{HEADER}{name}{rest}").into()).unwrap()
    }
}

/// Refuse an SVG that draws an image or takes too much memory or time. The
/// renderer would open any file that the icon names, also one on another
/// computer.
pub fn is_safe(svg: &str) -> bool {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(svg, options).is_ok_and(|document| {
        let has = |name| document.descendants().any(|n| n.tag_name().name() == name);
        !has("image")
            && !has("feImage")
            && crate::svg::ICON.holds(&document)
            && is_light(&document, has("text"))
    })
}

/// GPUI draws an icon at twice its own size first and then at the size of the
/// largest icons at most, which takes 512 pixels.
fn is_light(document: &roxmltree::Document, has_text: bool) -> bool {
    let mut options = usvg::Options::default();
    if has_text {
        options.fontdb = crate::views::system_fonts();
    }
    usvg::Tree::from_xmltree(document, &options).is_ok_and(|tree| {
        let size = tree.size();
        let longest = size.width().max(size.height());
        let scale = (longest * 2.).clamp(512., 8192.) / longest;
        let side = |side: f32| (side * scale).ceil() as u32;
        let canvas = (side(size.width()), side(size.height()));
        let transform = usvg::Transform::from_scale(scale, scale);
        crate::svg::fits(&tree, transform, canvas, crate::svg::ICON_WORK)
    })
}

fn directory() -> Result<PathBuf> {
    Ok(crate::plugin_paths::config_dir()?.join("icons"))
}

fn user_path(name: &str) -> Result<PathBuf> {
    check_name(name)?;
    Ok(directory()?.join(format!("{name}{SUFFIX}")))
}

/// The themes Settings offers. Changes reach the disk when the user saves.
#[derive(Default)]
pub struct Library {
    // Names only. A theme is about 1 MB, so read it when it is chosen.
    names: Vec<String>,
    original: Vec<String>,
    added: Vec<Set>,
    /// What the files of removed and renamed themes held at that time.
    removed: BTreeMap<String, blake3::Hash>,
}

impl Library {
    pub fn load() -> Result<Self> {
        let dir = directory()?;
        let mut names = Vec::new();
        if dir.exists() {
            for entry in fs::read_dir(dir)? {
                let name = entry?.file_name();
                names.extend(
                    name.to_str()
                        .and_then(|name| name.strip_suffix(SUFFIX))
                        .map(str::to_owned),
                );
            }
        }
        names.sort();
        Ok(Self {
            original: names.clone(),
            names,
            ..Self::default()
        })
    }

    /// IDs and display names, built-in themes first.
    pub fn list(&self) -> impl Iterator<Item = (String, &str)> {
        let builtin = BUILTINS.iter().map(|(id, text)| {
            let name = text[HEADER.len()..].lines().next().unwrap();
            ((*id).to_owned(), name)
        });
        let users = self.names.iter().map(|name| (user_id(name), name.as_str()));
        builtin.chain(users)
    }

    /// Load it where the result runs. Imports that are not saved are in memory.
    pub fn reader(&self, id: &str) -> impl FnOnce() -> Result<Set> + use<> {
        let added = self.added.iter().find(|set| user_id(&set.name) == id);
        let (added, id) = (added.cloned(), id.to_owned());
        move || added.map_or_else(|| Set::load(&id), Ok)
    }

    pub fn get(&self, id: &str) -> Result<Set> {
        self.reader(id)()
    }

    /// A free name that the disk can hold.
    pub fn unique(&self, name: &str) -> String {
        let name = storable(name);
        // An unsaved deletion still has its file.
        let taken = |name: &str| {
            self.list().any(|(_, other)| same_file(other, name))
                || self.original.iter().any(|other| same_file(other, name))
        };
        std::iter::once(name.clone())
            .chain((2..).map(|i| format!("{name} ({i})")))
            .find(|name| !taken(name))
            .unwrap()
    }

    pub fn add(&mut self, set: Set) -> Result<String> {
        check_name(&set.name)?;
        ensure!(
            self.unique(&set.name) == set.name,
            tr("Enter a different theme name.")
        );
        let id = user_id(&set.name);
        self.names.push(set.name.clone());
        self.added.push(set);
        Ok(id)
    }

    /// Add an imported theme. Without a name, choose a free one.
    pub fn import(&mut self, set: &Set, name: Option<String>) -> Result<String> {
        let name = name.unwrap_or_else(|| self.unique(&set.name));
        check_name(&name)?;
        self.add(set.renamed(&name))
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<String> {
        check_name(name)?;
        // Before the read, so a change in between keeps the file.
        let seen = self.seen(id);
        let new = self.add(self.get(id)?.renamed(name))?;
        self.remove(id);
        self.removed.extend(seen);
        Ok(new)
    }

    fn seen(&self, id: &str) -> Option<(String, blake3::Hash)> {
        let name = self.original.iter().find(|name| user_id(name) == id)?;
        Some((name.clone(), file_hash(name)?))
    }

    /// Whether `write` or `retire` has something to do.
    pub fn changed(&self) -> bool {
        self.names != self.original || !self.added.is_empty()
    }

    pub fn remove(&mut self, id: &str) {
        self.removed.extend(self.seen(id));
        self.names.retain(|name| user_id(name) != id);
        self.added.retain(|set| user_id(&set.name) != id);
    }

    /// Write new themes before the settings name them.
    pub fn write(&mut self) -> Result<()> {
        while let Some(set) = self.added.last() {
            super::write(&user_path(&set.name)?, set.text().as_bytes(), false)?;
            self.original.push(set.name.clone());
            self.added.pop();
        }
        Ok(())
    }

    /// Delete the files of removed themes once the settings no longer use them.
    /// Keep a file that someone edited meanwhile, like that of a color theme.
    pub fn retire(&mut self) -> Result<()> {
        for name in self.original.iter().filter(|n| !self.names.contains(n)) {
            if file_hash(name).as_ref() != self.removed.get(name) {
                continue;
            }
            let path = user_path(name)?;
            match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(e)
                        .with_context(|| msg("Check permissions for {}", &[&path.display()]));
                }
                _ => {}
            }
        }
        self.removed.clear();
        self.original = self.names.clone();
        Ok(())
    }
}

/// None for what no icon theme can be. Reading a pipe would never end.
fn file_hash(name: &str) -> Option<blake3::Hash> {
    hash_of(&user_path(name).ok()?)
}

fn hash_of(path: &Path) -> Option<blake3::Hash> {
    let info = fs::metadata(path).ok()?;
    (info.is_file() && info.len() <= LIMIT).then_some(())?;
    Some(blake3::hash(&fs::read(path).ok()?))
}

/// Find the rest of the line that starts with `key` and a tab.
fn find<'a>(section: &'a str, key: &str) -> Option<&'a str> {
    let bytes = section.as_bytes();
    let (mut low, mut high) = (0, bytes.len());
    while low < high {
        let middle = (low + high) / 2;
        let start = bytes[low..middle]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(low, |i| low + i + 1);
        let end = bytes[middle..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| middle + i);
        let (name, rest) = section[start..end].split_once('\t')?;
        match name.cmp(key) {
            std::cmp::Ordering::Less => low = end + 1,
            std::cmp::Ordering::Greater => high = start,
            std::cmp::Ordering::Equal => return Some(rest),
        }
    }
    None
}

/// Files that belong to a VS Code language, for themes that name languages.
pub fn language_files(id: &str) -> impl Iterator<Item = &'static str> {
    find(include_str!("../../../assets/files/languages.tsv"), id)
        .into_iter()
        .flat_map(|names| names.split('\t'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_pipe_is_refused_without_waiting_for_a_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pipe.gladicons");
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.unwrap().success());
        assert!(Set::read(&path).is_err());
        assert_eq!(hash_of(&path), None);
    }

    #[test]
    fn names_that_share_a_file_or_that_the_disk_refuses_are_not_free() {
        let set = |name: &str| Set::builtin(BUILTINS[3].1).renamed(name);
        let mut library = Library::default();
        library.add(set("Ink")).unwrap();
        assert_eq!(library.unique("Ink"), "Ink (2)");
        let ignores_case = cfg!(any(windows, target_os = "macos"));
        assert_eq!(library.add(set("ink")).is_err(), ignores_case);
        // An import chooses a name that Save can write.
        let id = library.import(&set("Night: 2"), None).unwrap();
        let free = ["user:Night: 2", "user:Night- 2"][usize::from(cfg!(windows))];
        assert_eq!(id, free);
    }

    #[test]
    fn bundled_themes_match_names_compound_extensions_and_expansion() {
        let [material, _, _, seti] = BUILTINS.map(|(_, text)| {
            // The generator must write the same order and references a user file needs.
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("a.gladicons");
            fs::write(&path, text).unwrap();
            assert_eq!(Set::read(&path).unwrap(), Set::builtin(text));
            let set = Set::builtin(text);
            for (icon, svg) in set.icons() {
                assert_eq!(set.drawing(icon), Some(svg), "{icon}");
            }
            for i in 0..4 {
                for (key, icons) in set.lines(i) {
                    assert_eq!(find(set.section(i), key), Some(icons), "{key}");
                }
            }
            let icons = set
                .icons()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
            assert_eq!(Set::build(set.name.clone(), set.tables(), &icons), set);
            assert_eq!(set.renamed("Other").renamed(&set.name), set);
            set
        });
        for (path, dir, expanded, expected) in [
            ("src", true, false, "folder-src"),
            ("src", true, true, "folder-src-open"),
            ("gladterm", true, true, "folder-open"),
            ("src/main.RS", false, false, "rust"),
            ("app.test.ts", false, false, "test-ts"),
            ("unknown.gladterm", false, false, "file"),
        ] {
            let icon = material.lookup(Path::new(path), dir, expanded, false);
            assert_eq!(icon, Some(expected), "{path}");
        }
        // Seti has no folders. The caller draws a plain one.
        assert_eq!(seti.lookup(Path::new("src"), true, false, false), None);
        assert_eq!(
            seti.lookup(Path::new("a.rs"), false, false, true),
            Some("_rust_light")
        );
        assert!(language_files("rust").any(|name| name == ".rs"));
    }

    #[test]
    fn icons_cannot_open_other_files() {
        let svg = |body: &str| {
            let icons = [("a".to_owned(), body.to_owned())].into();
            let table = [(String::new(), ["a".to_owned(), "a".to_owned()])].into();
            let tables = [table, Table::new(), Table::new(), Table::new()];
            let set = Set::build("A".into(), tables, &icons);
            set.drawing("a").is_some()
        };
        let head = "<svg xmlns='http://www.w3.org/2000/svg'";
        assert!(svg(&format!("{head}><path d='M0 0h1'/></svg>")));
        for body in [
            format!("{head}><image href='/dev/zero'/></svg>"),
            format!("{head} xmlns:x='http://www.w3.org/2000/svg'><x:image href='/a.png'/></svg>"),
            format!("{head}><filter><feImage href='/a.png'/></filter></svg>"),
            format!("<!DOCTYPE svg [<!ENTITY i \"<image href='/a.png'/>\">]>{head}>&i;</svg>"),
        ] {
            assert!(!svg(&body), "{body}");
        }
        let nested = format!(
            "{head} viewBox='0 0 9000 9000'>{}",
            "<g opacity='.5'>".repeat(9)
        );
        let end = "</g>".repeat(9);
        assert!(!svg(&format!(
            "{nested}<path d='M0 0h9000v9000H0'/>{end}</svg>"
        )));
    }

    #[test]
    fn damaged_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.gladicons");
        let good = "GladTerm file icons 1\nA\n[files]\n\tx\na\tx\n[extensions]\n[folders]\n[expanded]\n[icons]\nx\t<svg/>\n";
        fs::write(&path, good).unwrap();
        assert!(Set::read(&path).is_ok());
        for bad in [
            good.replace("\tx\na\tx\n", "a\tx\n\tx\n"),
            good.replace("a\tx", "a\tmissing"),
            good.replace("[folders]\n", ""),
            good.replace("\nA\n", "\n../A\n"),
            good.replace("icons 1", "icons 2"),
            good.replace("a\tx", "a"),
        ] {
            fs::write(&path, bad).unwrap();
            assert!(Set::read(&path).is_err());
        }
    }
}
