//! Paired themes. Only the settings window enumerates the user's library.
use super::{Appearance, Color, Preferences, Theme, Turn, syntax::Palette};
use crate::i18n::{msg, tr};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

pub const FOLLOW: &str = "follow_terminal";
pub const SUFFIX: &str = ".gladtheme.json";
pub static BUILTINS: LazyLock<Vec<(String, Family)>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("builtins.json")).expect("invalid bundled theme")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Ui,
    Terminal,
    Editor,
}
impl Layer {
    pub const ALL: [Self; 3] = [Self::Ui, Self::Terminal, Self::Editor];
    pub fn default_family(self) -> &'static Family {
        let layer = if self == Self::Editor {
            Self::Terminal
        } else {
            self
        };
        builtin(layer.default_id()).unwrap()
    }
    pub fn default_id(self) -> &'static str {
        match self {
            Self::Ui => "graphite-gray",
            Self::Terminal => "gladterm",
            Self::Editor => FOLLOW,
        }
    }
    /// The one theme of this layer that holds edited colors. Saving an edit
    /// replaces it. A theme of the user can never have this ID.
    pub fn custom_id(self) -> &'static str {
        match self {
            Self::Ui => "custom:interface",
            Self::Terminal => "custom:terminal",
            Self::Editor => "custom:editor",
        }
    }
    /// Its name for commands and exported files. Settings shows "Custom".
    fn custom_name(self) -> &'static str {
        match self {
            Self::Ui => "Custom interface",
            Self::Terminal => "Custom terminal",
            Self::Editor => "Custom editor",
        }
    }
    pub fn of_custom(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.custom_id() == id)
    }
}
/// Whether the user can rename and delete this theme.
pub fn is_own(id: &str) -> bool {
    id.starts_with("user:") || Layer::of_custom(id).is_some()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terminal {
    pub background: Color,
    pub foreground: Color,
    pub cursor: Color,
    pub cursor_text: Color,
    pub selection: Color,
    pub selected_text: Color,
    pub ansi: [Color; 16],
}

impl Terminal {
    pub fn resolve(&self, rgb: u32, slot: Option<u8>) -> u32 {
        match slot {
            Some(i @ 0..=15) => self.ansi[i as usize].0,
            Some(16) => self.foreground.0,
            Some(17) => self.background.0,
            _ => rgb,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    pub background: Color,
    pub foreground: Color,
    pub cursor: Color,
    pub selection: Color,
    pub selected_text: Color,
    pub line_number: Color,
    pub active_line_number: Color,
    pub current_line: Color,
    pub syntax: Palette,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui: Option<Theme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<Terminal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<Code>,
}
impl Parts {
    fn has(self, l: Layer) -> bool {
        match l {
            Layer::Ui => self.ui.is_some(),
            Layer::Terminal => self.terminal.is_some(),
            Layer::Editor => self.editor.is_some(),
        }
    }
    fn copy_layer(&mut self, src: Self, l: Layer) {
        match l {
            Layer::Ui => self.ui = src.ui,
            Layer::Terminal => self.terminal = src.terminal,
            Layer::Editor => self.editor = src.editor,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Family {
    pub version: u8,
    pub name: String,
    pub light: Parts,
    pub dark: Parts,
}
impl Family {
    /// Join imported modes. A missing layer keeps its current colors in that mode.
    pub fn complete(name: String, modes: [Option<Parts>; 2], current: &[Parts; 2]) -> Self {
        let mut modes = modes.map(Option::unwrap_or_default);
        for l in Layer::ALL {
            let has = modes.map(|parts| parts.has(l));
            for (i, parts) in modes.iter_mut().enumerate() {
                if has != [false; 2] && !has[i] {
                    parts.copy_layer(current[i], l);
                }
            }
        }
        let [dark, light] = modes;
        Self {
            version: 1,
            name,
            light,
            dark,
        }
    }
    pub fn has(&self, l: Layer) -> bool {
        self.light.has(l) && self.dark.has(l)
    }
    pub fn parts(&self, light: bool) -> Parts {
        if light { self.light } else { self.dark }
    }
    fn check(&self) -> Result<()> {
        ensure!(
            self.version == 1
                && self.dark != Parts::default()
                && Layer::ALL
                    .into_iter()
                    .all(|l| self.dark.has(l) == self.light.has(l)),
            tr("Choose a theme file with a light and dark palette.")
        );
        check_name(&self.name)
    }
    pub fn read(path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute() && path.to_string_lossy().ends_with(SUFFIX),
            tr("Use an absolute file path ending in .gladtheme.json.")
        );
        Self::read_file(path)
    }
    fn read_file(path: &Path) -> Result<Self> {
        let value: Self =
            serde_json::from_slice(&fs::read(path).with_context(|| path.display().to_string())?)
                .with_context(|| msg("Fix JSON in {}", &[&path.display()]))?;
        value.check()?;
        Ok(value)
    }
    #[cfg(test)]
    fn write(&self, path: &Path, replace: bool) -> Result<()> {
        super::write(path, &self.export(path)?, replace)
    }
    /// The content of a file with this name.
    pub fn export(&self, path: &Path) -> Result<Vec<u8>> {
        ensure!(
            path.is_absolute() && path.to_string_lossy().ends_with(SUFFIX),
            tr("Use an absolute file path ending in .gladtheme.json.")
        );
        self.bytes()
    }
    fn bytes(&self) -> Result<Vec<u8>> {
        self.check()?;
        Ok(serde_json::to_vec_pretty(self)?)
    }
}
pub(super) fn check_name(name: &str) -> Result<()> {
    ensure!(
        !name.trim().is_empty()
            && name.trim() == name
            && !name.starts_with('.')
            && !name.contains(['/', '\\'])
            && !name.contains(char::is_control)
            // Leave room for the suffix in a file name of 255 bytes.
            && name.len() <= 240,
        tr("Enter a different theme name.")
    );
    Ok(())
}
/// Windows and macOS usually keep one file for names that differ only in case.
const IGNORES_CASE: bool = cfg!(any(windows, target_os = "macos"));

/// Whether two themes would share a file.
pub(super) fn same_file(a: &str, b: &str) -> bool {
    a == b || IGNORES_CASE && a.to_lowercase() == b.to_lowercase()
}
/// Replace what a file name cannot hold on this system.
pub(super) fn storable(name: &str) -> String {
    name.replace(
        |c: char| cfg!(windows) && matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'),
        "-",
    )
}
/// Make a valid file name from a name another app allows.
pub(super) fn clean_name(name: &str) -> String {
    let name: String = storable(name)
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if matches!(c, '/' | '\\') { '-' } else { c })
        .take(60)
        .collect();
    let name = name.trim_start_matches('.').trim();
    if name.is_empty() { "Theme" } else { name }.to_owned()
}
fn directory() -> Result<PathBuf> {
    Ok(crate::plugin_paths::config_dir()?.join("themes"))
}
/// The file of a theme that is not built in.
fn path(dir: &Path, id: &str) -> Result<PathBuf> {
    let file = if Layer::of_custom(id).is_some() {
        // Without the suffix it cannot meet the file of a named theme.
        format!("{}.json", id.replace(':', "-"))
    } else {
        let name = id.strip_prefix("user:").unwrap_or(id);
        check_name(name)?;
        format!("{name}{SUFFIX}")
    };
    Ok(dir.join(file))
}
fn read_custom(l: Layer, path: &Path) -> Result<Family> {
    let mut family = Family::read_file(path)?;
    ensure!(
        family.has(l),
        tr("Choose a theme file with a light and dark palette.")
    );
    family.name = l.custom_name().into();
    Ok(family)
}
/// Read the file of a theme that is not built in.
fn read_own(id: &str, path: &Path) -> Result<Family> {
    match Layer::of_custom(id) {
        Some(l) => read_custom(l, path),
        None => Family::read(path),
    }
}
pub fn user_id(name: &str) -> String {
    format!("user:{name}")
}
pub fn builtin(id: &str) -> Option<&'static Family> {
    BUILTINS.iter().find(|(k, _)| k == id).map(|(_, f)| f)
}
pub fn defaults() -> [Parts; 2] {
    let ui = Layer::Ui.default_family();
    let code = Layer::Terminal.default_family();
    [false, true].map(|light| Parts {
        ui: ui.parts(light).ui,
        ..code.parts(light)
    })
}
impl Preferences {
    pub fn id(&self, l: Layer) -> &str {
        match l {
            Layer::Ui => &self.color_scheme,
            Layer::Terminal => &self.terminal_theme,
            Layer::Editor => &self.editor_theme,
        }
    }
    pub fn set_id(&mut self, l: Layer, id: String) {
        *match l {
            Layer::Ui => &mut self.color_scheme,
            Layer::Terminal => &mut self.terminal_theme,
            Layer::Editor => &mut self.editor_theme,
        } = id;
    }
    pub fn raw(&self) -> Parts {
        self.paint[usize::from(self.is_light())]
    }
    pub fn colors(&self) -> &Theme {
        self.paint[usize::from(self.is_light())]
            .ui
            .as_ref()
            .unwrap()
    }
    fn background(&self, color: Color) -> Color {
        if self.use_scheme_background {
            self.colors().background
        } else {
            color
        }
    }
    pub fn terminal(&self) -> Terminal {
        let mut t = self.raw().terminal.unwrap();
        t.background = self.background(t.background);
        t
    }
    pub fn code(&self) -> Code {
        let mut t = self.raw().editor.unwrap();
        t.background = self.background(t.background);
        t
    }
    pub fn export(&self, name: String, only: Option<Layer>) -> Family {
        let extract = |parts: Parts| match only {
            Some(l) => {
                let mut out = Parts::default();
                out.copy_layer(parts, l);
                out
            }
            None => parts,
        };
        Family {
            version: 1,
            name,
            dark: extract(self.paint[0]),
            light: extract(self.paint[1]),
        }
    }
    pub fn select_family(&mut self, l: Layer, id: &str, lib: &Library) -> Result<()> {
        if l == Layer::Editor && id == FOLLOW {
            // Terminal-only files have no syntax palette.
            let pair = lib
                .get(&self.terminal_theme)
                .filter(|f| f.has(l))
                .unwrap_or_else(|| l.default_family());
            self.set_layer(l, pair);
        } else {
            let f = lib
                .get(id)
                .filter(|f| fits(id, f, l))
                .ok_or_else(|| anyhow::anyhow!(msg("Theme not found: {}", &[&id])))?;
            self.set_layer(l, f);
        }
        self.set_id(l, id.into());
        if l == Layer::Terminal && self.editor_theme == FOLLOW {
            self.select_family(Layer::Editor, FOLLOW, lib)?;
        }
        Ok(())
    }
    fn set_layer(&mut self, l: Layer, f: &Family) {
        self.paint[0].copy_layer(f.dark, l);
        self.paint[1].copy_layer(f.light, l);
    }
    /// A theme that cannot be used keeps its saved ID and the default colors.
    /// Its file may return. Returns the first reason to show the user.
    pub fn load_themes(&mut self) -> Option<String> {
        let mut lib = Library::default();
        let mut error = None;
        for l in Layer::ALL {
            let id = self.id(l).to_owned();
            if is_own(&id) && lib.get(&id).is_none() {
                let name = id.strip_prefix("user:");
                let file = directory().and_then(|dir| path(&dir, &id));
                match file.and_then(|p| read_own(&id, &p)) {
                    Ok(file) if name.is_none_or(|name| file.name == name) => {
                        lib.users.push((id, file));
                    }
                    Ok(_) => {}
                    Err(e) => {
                        error.get_or_insert_with(|| {
                            let name = name.unwrap_or(&id);
                            format!("{} · {e:#}", msg("Theme not found: {}", &[&name]))
                        });
                    }
                }
            }
        }
        for l in Layer::ALL {
            let id = self.id(l).to_owned();
            if let Err(e) = self.select_family(l, &id, &lib) {
                error.get_or_insert_with(|| e.to_string());
            }
        }
        error
    }
}

/// Whether a layer can use this theme. The editor colors in the custom theme
/// of the terminal are only for an editor that follows it.
pub fn fits(id: &str, f: &Family, l: Layer) -> bool {
    f.has(l) && Layer::of_custom(id).is_none_or(|own| own == l)
}
/// The colors of a layer differ from those of a theme.
fn differs(options: &Preferences, f: &Family, l: Layer) -> bool {
    [false, true].into_iter().any(|light| {
        let p = options.paint[usize::from(light)];
        let b = f.parts(light);
        match l {
            Layer::Ui => p.ui != b.ui,
            Layer::Terminal => p.terminal != b.terminal,
            Layer::Editor => p.editor != b.editor,
        }
    })
}

#[derive(Clone, Default)]
pub struct Library {
    /// The custom themes, then the named ones.
    pub users: Vec<(String, Family)>,
    original: Vec<(String, Family)>,
}
impl Library {
    pub fn load() -> Result<Self> {
        Self::load_from(&directory()?)
    }
    fn load_from(dir: &Path) -> Result<Self> {
        let mut lib = Self::default();
        if !dir.exists() {
            return Ok(lib);
        }
        for e in fs::read_dir(dir)? {
            let e = e?;
            let name = e.file_name();
            if let Some(stem) = name.to_str().and_then(|s| s.strip_suffix(SUFFIX))
                // Follow links, as the windows do.
                && e.path().is_file()
                && let Ok(f) = Family::read(&e.path())
                && stem == f.name
            {
                lib.users.push((user_id(stem), f));
            }
        }
        for l in Layer::ALL {
            let id = l.custom_id();
            if let Ok(f) = read_custom(l, &path(dir, id)?) {
                lib.users.push((id.into(), f));
            }
        }
        // "custom:" comes before "user:".
        lib.users.sort_by(|a, b| a.0.cmp(&b.0));
        lib.original = lib.users.clone();
        Ok(lib)
    }
    pub fn get(&self, id: &str) -> Option<&Family> {
        builtin(id).or_else(|| self.users.iter().find(|(k, _)| k == id).map(|(_, f)| f))
    }
    pub fn list(&self, l: Layer) -> impl Iterator<Item = &(String, Family)> {
        BUILTINS
            .iter()
            .chain(&self.users)
            .filter(move |(id, f)| fits(id, f, l))
    }
    /// A free name that the disk can hold.
    pub fn unique(&self, name: &str) -> String {
        let name = storable(name);
        let mut label = name.clone();
        let mut i = 2;
        while BUILTINS
            .iter()
            .chain(&self.users)
            .any(|(_, f)| same_file(&f.name, &label))
            // An unsaved deletion still has its file. Only a theme with
            // exactly its name replaces it.
            || self
                .original
                .iter()
                .any(|(_, f)| f.name != label && same_file(&f.name, &label))
            || Layer::ALL.iter().any(|l| l.custom_name() == label)
            // Settings shows the custom themes with this name.
            || ["Custom", tr("Custom")].contains(&label.as_str())
        {
            label = format!("{name} ({i})");
            i += 1;
        }
        label
    }
    pub fn add(&mut self, f: Family) -> Result<String> {
        f.check()?;
        ensure!(
            self.unique(&f.name) == f.name,
            tr("Enter a different theme name.")
        );
        let id = user_id(&f.name);
        self.users.push((id.clone(), f));
        Ok(id)
    }
    /// A theme by its ID or its name. Names are unique.
    pub fn find(&self, theme: &str) -> Option<&(String, Family)> {
        let all = || BUILTINS.iter().chain(&self.users);
        all()
            .find(|(id, _)| id == theme)
            .or_else(|| all().find(|(_, f)| f.name == theme))
    }
    /// The theme behind the colors of a layer.
    pub fn base(&self, options: &Preferences, l: Layer) -> &Family {
        let id = options.id(l);
        let id = if id == FOLLOW {
            &options.terminal_theme
        } else {
            id
        };
        self.get(id)
            .filter(|f| f.has(l))
            .unwrap_or_else(|| l.default_family())
    }
    pub fn modified(&self, options: &Preferences, l: Layer) -> bool {
        differs(options, self.base(options, l), l)
    }
    /// Whether saving the edited colors replaces other saved ones that the
    /// edit did not start from.
    pub fn replaces_custom(&self, options: &Preferences, l: Layer) -> bool {
        let id = l.custom_id();
        options.id(l) != id
            && self.modified(options, l)
            && self.get(id).is_some_and(|f| differs(options, f, l))
    }
    fn edited(&self, options: &Preferences, l: Layer, name: String) -> Family {
        let mut f = options.export(name, Some(l));
        if l == Layer::Terminal {
            let base = self.base(options, l);
            f.light.editor = base.light.editor;
            f.dark.editor = base.dark.editor;
        }
        f
    }
    /// Save the colors of a layer as a new theme and use it.
    pub fn save_copy(&mut self, options: &mut Preferences, l: Layer, name: String) -> Result<()> {
        let id = self.add(self.edited(options, l, name))?;
        options.set_id(l, id);
        Ok(())
    }
    /// Keep edited editor colors when the terminal theme they follow changes.
    /// They are still an unsaved edit.
    pub fn preserve_editor(&self, options: &mut Preferences) {
        if options.editor_theme == FOLLOW && self.modified(options, Layer::Editor) {
            options.set_id(Layer::Editor, Layer::Terminal.default_id().into());
        }
    }
    /// Edited colors become the custom theme of their layer.
    pub fn stage(&mut self, options: &mut Preferences) {
        for l in [Layer::Editor, Layer::Terminal, Layer::Ui] {
            if self.modified(options, l) {
                let id = l.custom_id();
                let f = self.edited(options, l, l.custom_name().into());
                match self.users.iter_mut().find(|(key, _)| key == id) {
                    Some((_, old)) => *old = f,
                    None => self.users.insert(0, (id.into(), f)),
                }
                options.set_id(l, id.into());
            }
        }
    }
    /// Go back to the default theme of a layer.
    pub fn reset(&mut self, options: &mut Preferences, l: Layer) -> Result<()> {
        if l == Layer::Terminal {
            self.preserve_editor(options);
        }
        options.select_family(l, l.default_id(), self)
    }
    /// Add an imported theme and use the included layers. A theme with one
    /// mode also switches to that mode, to show the colors that changed.
    pub fn import(
        &mut self,
        options: &mut Preferences,
        mut family: Family,
        included: [bool; 3],
        only_light: Option<bool>,
    ) -> Result<String> {
        for l in Layer::ALL {
            if !included[l as usize] {
                family.clear(l);
            }
        }
        let id = self.add(family)?;
        if included[Layer::Terminal as usize] && !included[Layer::Editor as usize] {
            self.preserve_editor(options);
        }
        for l in Layer::ALL {
            if included[l as usize] {
                options.select_family(l, &id, self)?;
            }
        }
        if let Some(light) = only_light {
            options.appearance = if light {
                Appearance::Light
            } else {
                Appearance::Dark
            };
        }
        Ok(id)
    }
    pub fn rename(&mut self, options: &mut Preferences, old: &str, name: String) -> Result<String> {
        let mut f = self
            .users
            .iter()
            .find(|(id, _)| id == old)
            .ok_or_else(|| anyhow::anyhow!(msg("Theme not found: {}", &[&old])))?
            .1
            .clone();
        f.name = name;
        let new = self.add(f)?;
        self.users.retain(|(id, _)| id != old);
        for l in Layer::ALL {
            if options.id(l) == old {
                options.set_id(l, new.clone());
            }
        }
        Ok(new)
    }
    /// Delete a theme. Layers that use it get their default theme.
    pub fn remove(&mut self, options: &mut Preferences, id: &str) -> Result<()> {
        if options.id(Layer::Terminal) == id {
            self.preserve_editor(options);
        }
        self.users.retain(|(key, _)| key != id);
        for l in Layer::ALL {
            if options.id(l) == id {
                options.select_family(l, l.default_id(), self)?;
            }
        }
        Ok(())
    }
    /// Whether `save` has files to write or delete.
    pub fn changed(&self) -> bool {
        self.users != self.original
    }
    /// Write the referenced files before changing settings, then retire unused files.
    pub fn save(&mut self, settings: &Preferences, turn: &Turn) -> Result<()> {
        let dir = directory()?;
        self.write(&dir)?;
        settings.save(turn).map_err(|e| {
            anyhow::anyhow!(msg(
                "Check write access to gladterm/settings.json. {}",
                &[&e]
            ))
        })?;
        self.retire(&dir)
    }
    fn write(&mut self, dir: &Path) -> Result<()> {
        for (id, f) in &self.users {
            let prior = self.original.iter_mut().find(|(key, _)| key == id);
            if prior.as_ref().is_some_and(|(_, prior)| prior == f) {
                continue;
            }
            let file = path(dir, id)?;
            // The last save of custom colors counts. Another theme can take
            // the name of a deleted one whose file did not change.
            let replace = Layer::of_custom(id).is_some()
                || prior
                    .as_ref()
                    .is_some_and(|(_, prior)| Family::read(&file).is_ok_and(|now| now == *prior));
            // `load` leaves out a file that it cannot read. Keep that one.
            if prior.is_none()
                && let Some(l) = Layer::of_custom(id)
                && (file.is_symlink() || file.try_exists()?)
            {
                read_custom(l, &file).with_context(|| msg("Fix JSON in {}", &[&file.display()]))?;
            }
            super::write(&file, &f.bytes()?, replace)?;
            match prior {
                Some((_, prior)) => *prior = f.clone(),
                None => self.original.push((id.clone(), f.clone())),
            }
        }
        Ok(())
    }
    fn retire(&mut self, dir: &Path) -> Result<()> {
        for (id, old) in &self.original {
            if self.get(id).is_none() {
                old.retire(id, &path(dir, id)?)?;
            }
        }
        self.original = self.users.clone();
        Ok(())
    }
}
impl Family {
    // Keep a file that someone edited after Settings read it.
    fn retire(&self, id: &str, file: &Path) -> Result<()> {
        if read_own(id, file).is_ok_and(|saved| saved == *self) {
            fs::remove_file(file)
                .with_context(|| msg("Check permissions for {}", &[&file.display()]))?;
        }
        Ok(())
    }
    pub fn clear(&mut self, l: Layer) {
        for parts in [&mut self.light, &mut self.dark] {
            parts.copy_layer(Parts::default(), l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrade_keeps_damaged_and_read_only_palettes_when_saving_other_colors() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dir = dir.path();
        let other = path(dir, "user:Other")?;
        let mut palette = Layer::Ui.default_family().clone();
        palette.name = "Other".into();
        palette.write(&other, false)?;
        let original = fs::read(&other)?;
        let id = Layer::Ui.custom_id();
        let file = path(dir, id)?;
        let mut future = serde_json::to_value(&palette)?;
        future["future"] = true.into();
        let unknown = serde_json::to_vec(&future)?;
        for bad in [
            b"".as_slice(),
            b"broken",
            &original[..32],
            br#"{"version":"one"}"#,
            &unknown,
        ] {
            fs::write(&file, bad)?;
            let mut library = Library::load_from(dir)?;
            library.users.push((id.into(), palette.clone()));
            assert!(library.write(dir).is_err());
            let reopened = Library::load_from(dir)?;
            assert!(reopened.get(id).is_none());
            assert_eq!(reopened.get("user:Other"), Some(&palette));
            assert_eq!(fs::read(&file)?, bad);
            assert_eq!(fs::read(&other)?, original);
        }
        let mut mode = other.metadata()?.permissions();
        mode.set_readonly(true);
        fs::set_permissions(&other, mode)?;
        assert!(palette.write(&other, true).is_err());
        assert_eq!(Family::read(&other)?, palette);
        Ok(())
    }

    #[test]
    fn paired_palettes_round_trip_and_follow_only_when_requested() -> Result<()> {
        let mut p = Preferences::default();
        let lib = Library::default();
        let dir = tempfile::tempdir()?;
        assert_eq!(lib.list(Layer::Terminal).count(), 17);
        for layer in [Layer::Terminal, Layer::Editor] {
            assert_eq!(lib.list(layer).next().unwrap().0, "gladterm");
        }
        assert_eq!(lib.list(Layer::Ui).count(), 10);
        assert_eq!(
            lib.list(Layer::Ui).next().unwrap().0,
            Layer::Ui.default_id()
        );
        for (id, pair) in BUILTINS.iter() {
            let file = dir.path().join(format!("{id}{SUFFIX}"));
            pair.write(&file, false)?;
            assert_eq!(Family::read(&file)?, *pair);
            assert!(pair.write(&file, false).is_err());
            if pair.has(Layer::Terminal) {
                p.select_family(Layer::Terminal, id, &lib)?;
                assert_eq!(p.paint[0].editor, pair.dark.editor);
                assert_eq!(p.paint[1].editor, pair.light.editor);
            }
        }
        p.select_family(Layer::Editor, "catppuccin", &lib)?;
        let syntax = p.code();
        p.select_family(Layer::Terminal, "github", &lib)?;
        assert_eq!(p.code(), syntax);
        assert!(p.use_scheme_background);
        let original = p.raw();
        assert_eq!(p.code().background, p.colors().background);
        assert_eq!(p.terminal().ansi, original.terminal.unwrap().ansi);
        p.use_scheme_background = false;
        assert_eq!(p.terminal(), original.terminal.unwrap());
        assert_eq!(p.code(), original.editor.unwrap());
        Ok(())
    }

    #[test]
    fn a_missing_theme_keeps_its_id_and_uses_default_colors() {
        let id = "user:Missing 6c1f";
        let mut p = Preferences {
            color_scheme: id.into(),
            terminal_theme: id.into(),
            editor_theme: "catppuccin".into(),
            ..Preferences::default()
        };
        assert!(p.load_themes().unwrap().contains("Missing 6c1f"));
        assert_eq!((p.id(Layer::Ui), p.id(Layer::Terminal)), (id, id));
        let [dark, _] = defaults();
        assert_eq!(
            (p.paint[0].ui, p.paint[0].terminal),
            (dark.ui, dark.terminal)
        );
        // Other layers still load.
        assert_eq!(
            p.paint[0].editor,
            builtin("catppuccin").unwrap().dark.editor
        );
        assert!(Preferences::default().load_themes().is_none());

        // An imported dark terminal keeps the light one. Other layers stay out.
        let current = p.paint;
        let dark = Parts {
            terminal: builtin("github").unwrap().dark.terminal,
            ..Default::default()
        };
        let family = Family::complete("One mode".into(), [Some(dark), None], &current);
        family.check().unwrap();
        assert_eq!(family.dark, dark);
        assert_eq!(family.light.terminal, current[1].terminal);
        assert!(!family.has(Layer::Editor) && !family.has(Layer::Ui));
    }

    #[test]
    fn replace_only_a_confirmed_export_and_retire_only_an_unchanged_file() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join(format!("Mine{SUFFIX}"));
        let mine = builtin("github").unwrap();
        let other = builtin("catppuccin").unwrap();
        mine.write(&file, false)?;
        assert!(other.write(&file, false).is_err());
        assert_eq!(Family::read(&file)?, *mine);
        other.write(&file, true)?;
        assert_eq!(Family::read(&file)?, *other);

        mine.retire("user:Mine", &file)?;
        assert_eq!(Family::read(&file)?, *other);
        fs::write(&file, "{")?;
        other.retire("user:Mine", &file)?;
        assert!(file.exists());
        other.write(&file, true)?;
        other.retire("user:Mine", &file)?;
        assert!(!file.exists());
        other.retire("user:Mine", &file)
    }

    fn accent(options: &mut Preferences, light: bool, color: u32) {
        let ui = options.paint[usize::from(light)].ui.as_mut().unwrap();
        ui.accent = Color(color);
    }

    #[test]
    fn edits_keep_one_custom_theme_and_the_last_save_counts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dir = dir.path();
        let id = Layer::Ui.custom_id();
        let files = || fs::read_dir(dir).unwrap().count();
        let mut p = Preferences::default();
        let mut lib = Library::load_from(dir)?;
        p.select_family(Layer::Ui, "sky", &lib)?;
        let before = lib.list(Layer::Ui).count();
        for color in [1, 2] {
            accent(&mut p, false, color);
            accent(&mut p, true, color + 10);
            assert!(!lib.replaces_custom(&p, Layer::Ui));
            lib.stage(&mut p);
            assert_eq!(p.id(Layer::Ui), id);
            lib.write(dir)?;
            lib.retire(dir)?;
            assert_eq!(files(), 1);
            assert_eq!(lib.list(Layer::Ui).count(), before + 1);
            assert_eq!(lib.list(Layer::Ui).last().unwrap().0, id);
        }
        // Two others read the same state. Both can save, and the last one counts.
        let mut others = [Library::load_from(dir)?, Library::load_from(dir)?];
        for (i, other) in others.iter_mut().enumerate() {
            let mut p = p.clone();
            accent(&mut p, false, 20 + i as u32);
            other.stage(&mut p);
            other.write(dir)?;
            other.retire(dir)?;
        }
        assert_eq!(files(), 1);
        let now = Library::load_from(dir)?;
        let family = now.get(id).unwrap();
        assert_eq!(family.dark.ui.unwrap().accent, Color(21));
        assert_eq!(family.light.ui.unwrap().accent, Color(12));

        // Deleting it does not remove what someone else saved meanwhile.
        lib.remove(&mut p, id)?;
        assert_eq!(p.id(Layer::Ui), Layer::Ui.default_id());
        lib.write(dir)?;
        lib.retire(dir)?;
        assert_eq!(files(), 1);
        let mut lib = now;
        p.select_family(Layer::Ui, id, &lib)?;
        // Rename makes it a named theme. The next edit makes a new custom one.
        let mine = lib.rename(&mut p, id, "Mine".into())?;
        lib.write(dir)?;
        lib.retire(dir)?;
        assert_eq!((files(), p.id(Layer::Ui)), (1, mine.as_str()));
        accent(&mut p, false, 30);
        lib.stage(&mut p);
        assert_eq!(p.id(Layer::Ui), id);
        assert_eq!(lib.get(&mine).unwrap().dark.ui.unwrap().accent, Color(21));
        // Delete, then edit again before one save.
        lib.write(dir)?;
        lib.remove(&mut p, id)?;
        accent(&mut p, false, 31);
        lib.stage(&mut p);
        lib.write(dir)?;
        lib.retire(dir)?;
        assert_eq!(files(), 2);
        lib.remove(&mut p, id)?;
        lib.write(dir)?;
        lib.retire(dir)?;
        assert_eq!(files(), 1);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_theme_stays_in_use() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let elsewhere = tempfile::tempdir()?;
        let theme = Family {
            name: "Mine".into(),
            ..builtin("sky").unwrap().clone()
        };
        let file = elsewhere.path().join("mine.gladtheme.json");
        theme.write(&file, false)?;
        let link = path(dir.path(), "user:Mine")?;
        std::os::unix::fs::symlink(&file, &link)?;
        // Reading a link to a device or a folder must not stop the list.
        std::os::unix::fs::symlink("/dev/zero", path(dir.path(), "user:Device")?)?;
        std::os::unix::fs::symlink(dir.path(), path(dir.path(), "user:Folder")?)?;

        let mut lib = Library::load_from(dir.path())?;
        assert_eq!(lib.users, [("user:Mine".to_owned(), theme)]);
        let mut p = Preferences::default();
        p.select_family(Layer::Ui, "user:Mine", &lib)?;
        assert!(!lib.modified(&p, Layer::Ui));
        lib.stage(&mut p);
        assert_eq!(p.id(Layer::Ui), "user:Mine");
        assert!(!lib.changed());

        // Deleting it removes the link only.
        lib.remove(&mut p, "user:Mine")?;
        lib.retire(dir.path())?;
        assert!(!link.is_symlink() && file.exists());
        Ok(())
    }

    #[test]
    fn a_damaged_custom_theme_is_not_replaced() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let id = Layer::Ui.custom_id();
        let file = path(dir.path(), id)?;
        fs::write(&file, "{ my colors")?;
        let mut lib = Library::load_from(dir.path())?;
        assert!(lib.users.is_empty());
        let mine = Family {
            name: Layer::Ui.custom_name().into(),
            ..Layer::Ui.default_family().clone()
        };
        lib.users.push((id.into(), mine.clone()));
        let error = lib.write(dir.path()).unwrap_err().to_string();
        assert!(error.contains(&*file.to_string_lossy()), "{error}");
        assert_eq!(fs::read_to_string(&file)?, "{ my colors");
        // Another window saved one since. The last save counts.
        crate::theme::write(&file, &mine.bytes()?, true)?;
        lib.write(dir.path())?;
        assert_eq!(lib.original.len(), 1);
        Ok(())
    }

    #[test]
    fn custom_themes_of_the_layers_stay_apart() -> Result<()> {
        let mut p = Preferences::default();
        let mut lib = Library::default();
        let keyword = |p: &mut Preferences, color| {
            let editor = p.paint[0].editor.as_mut().unwrap();
            editor.syntax.keyword = Color(color);
        };
        let [terminal, editor] = [Layer::Terminal, Layer::Editor].map(Layer::custom_id);
        // The editor follows a custom terminal with the colors of its base.
        p.select_family(Layer::Terminal, "github", &lib)?;
        p.paint[0].terminal.as_mut().unwrap().cursor = Color(1);
        lib.stage(&mut p);
        assert_eq!(
            (p.id(Layer::Terminal), p.id(Layer::Editor)),
            (terminal, FOLLOW)
        );
        p.select_family(Layer::Editor, FOLLOW, &lib)?;
        assert_eq!(p.paint[0].editor, builtin("github").unwrap().dark.editor);
        assert!(lib.list(Layer::Editor).all(|(id, _)| id != terminal));
        assert!(p.select_family(Layer::Editor, terminal, &lib).is_err());

        // Edits of a following editor survive another terminal theme.
        keyword(&mut p, 2);
        lib.preserve_editor(&mut p);
        p.select_family(Layer::Terminal, "catppuccin", &lib)?;
        assert!(lib.get(editor).is_none() && lib.modified(&p, Layer::Editor));
        lib.stage(&mut p);
        assert_eq!(
            (p.id(Layer::Terminal), p.id(Layer::Editor)),
            ("catppuccin", editor)
        );
        assert_eq!(p.paint[0].editor.unwrap().syntax.keyword, Color(2));
        assert_eq!(
            lib.get(terminal).unwrap().dark.editor,
            builtin("github").unwrap().dark.editor
        );

        // Only an edit that did not start from the saved custom theme warns.
        keyword(&mut p, 3);
        assert!(!lib.replaces_custom(&p, Layer::Editor));
        p.select_family(Layer::Editor, "github", &lib)?;
        assert!(!lib.replaces_custom(&p, Layer::Editor));
        keyword(&mut p, 4);
        assert!(lib.replaces_custom(&p, Layer::Editor));
        assert!(!lib.replaces_custom(&p, Layer::Terminal));

        // A theme that the user once named "Custom" stays. New ones cannot
        // take the names of the custom themes.
        let own = Family {
            name: "Custom".into(),
            ..builtin("github").unwrap().clone()
        };
        lib.users.push((user_id("Custom"), own.clone()));
        lib.stage(&mut p);
        assert_eq!(lib.get("user:Custom"), Some(&own));
        assert_eq!(lib.users.len(), 3);
        for l in Layer::ALL {
            let name = l.custom_name().to_owned();
            assert!(lib.save_copy(&mut p, l, name).is_err());
        }
        Ok(())
    }

    #[test]
    fn names_that_share_a_file_or_that_the_disk_refuses_are_not_free() -> Result<()> {
        let theme = |name: &str| Family {
            name: name.into(),
            ..builtin("sky").unwrap().clone()
        };
        let dir = tempfile::tempdir()?;
        let mut p = Preferences::default();
        let mut lib = Library::default();
        let ink = lib.add(theme("Ink"))?;
        assert_eq!(lib.unique("Ink"), "Ink (2)");
        let other = if IGNORES_CASE { "ink (2)" } else { "ink" };
        assert_eq!(lib.unique("ink"), other);
        assert_eq!(lib.add(theme("ink")).is_err(), IGNORES_CASE);
        lib.add(theme(&lib.unique("INK")))?;
        lib.write(dir.path())?;
        // The file stays until the next save.
        let mut lib = Library::load_from(dir.path())?;
        lib.remove(&mut p, &ink)?;
        assert_eq!(lib.unique("Ink"), "Ink");
        assert_eq!(lib.unique("iNK") == "iNK", !IGNORES_CASE);

        let name = "Night: 2";
        let free = if cfg!(windows) { "Night- 2" } else { name };
        assert_eq!(lib.unique(name), free);
        assert_eq!(lib.add(theme(name)).is_err(), free != name);
        Ok(())
    }

    #[test]
    fn reject_incomplete_or_invalid_palette_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("bad.gladtheme.json");
        let mut pair = builtin("github").unwrap().clone();
        pair.dark.editor = None;
        fs::write(&file, serde_json::to_vec(&pair)?)?;
        assert!(Family::read(&file).is_err());
        pair.light.editor = None;
        let mut value = serde_json::to_value(&pair)?;
        value["dark"]["terminal"]["ansi"][3] = "invalid".into();
        fs::write(&file, serde_json::to_vec(&value)?)?;
        assert!(Family::read(&file).is_err());
        Ok(())
    }
}
