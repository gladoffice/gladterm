//! Paired themes. Only the settings window enumerates the user's library.
use super::{Appearance, Color, Preferences, Theme, syntax::Palette};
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
        let value: Self =
            serde_json::from_slice(&fs::read(path).with_context(|| path.display().to_string())?)
                .with_context(|| msg("Fix JSON in {}", &[&path.display()]))?;
        value.check()?;
        Ok(value)
    }
    pub fn write(&self, path: &Path, replace: bool) -> Result<()> {
        self.check()?;
        ensure!(
            path.is_absolute() && path.to_string_lossy().ends_with(SUFFIX),
            tr("Use an absolute file path ending in .gladtheme.json.")
        );
        super::write(path, &serde_json::to_vec_pretty(self)?, replace)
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
/// Make a valid file name from a name another app allows.
pub(super) fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '/' | '\\' => '-',
            ':' | '*' | '?' | '"' | '<' | '>' | '|' if cfg!(windows) => '-',
            c => c,
        })
        .take(60)
        .collect();
    let name = name.trim_start_matches('.').trim();
    if name.is_empty() { "Theme" } else { name }.to_owned()
}
fn directory() -> Result<PathBuf> {
    Ok(crate::plugin_paths::config_dir()?.join("themes"))
}
fn path(name: &str) -> Result<PathBuf> {
    check_name(name)?;
    Ok(directory()?.join(format!("{name}{SUFFIX}")))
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
        let family = lib.get(id);
        if l == Layer::Editor && id == FOLLOW {
            // Terminal-only files have no syntax palette.
            let pair = lib
                .get(&self.terminal_theme)
                .filter(|f| f.has(l))
                .unwrap_or_else(|| l.default_family());
            self.set_layer(l, pair);
        } else {
            let f = family
                .filter(|f| f.has(l))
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
            if let Some(name) = id.strip_prefix("user:")
                && lib.get(&id).is_none()
            {
                match path(name).and_then(|p| Family::read(&p)) {
                    Ok(file) if file.name == name => lib.users.push((id, file)),
                    Ok(_) => {}
                    Err(e) => {
                        error.get_or_insert_with(|| {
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

#[derive(Default)]
pub struct Library {
    pub users: Vec<(String, Family)>,
    original: Vec<(String, Family)>,
}
impl Library {
    pub fn load() -> Result<Self> {
        let mut lib = Self::default();
        let dir = directory()?;
        if !dir.exists() {
            return Ok(lib);
        }
        for e in fs::read_dir(dir)? {
            let e = e?;
            let name = e.file_name();
            if let Some(stem) = name.to_str().and_then(|s| s.strip_suffix(SUFFIX))
                && e.file_type()?.is_file()
                && let Ok(f) = Family::read(&e.path())
                && stem == f.name
            {
                lib.users.push((user_id(stem), f));
            }
        }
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
            .filter(move |(_, f)| f.has(l))
    }
    pub fn unique(&self, name: &str) -> String {
        let mut label = name.to_owned();
        let mut i = 2;
        while self.get(&user_id(&label)).is_some() || BUILTINS.iter().any(|(_, f)| f.name == label)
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
        let f = self.base(options, l);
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
    /// Save the colors of a layer as a new theme and use it.
    pub fn save_copy(&mut self, options: &mut Preferences, l: Layer, name: String) -> Result<()> {
        let mut f = options.export(name, Some(l));
        if l == Layer::Terminal {
            let base = self.base(options, l);
            f.light.editor = base.light.editor;
            f.dark.editor = base.dark.editor;
        }
        let id = self.add(f)?;
        options.set_id(l, id);
        Ok(())
    }
    /// Keep edited editor colors when the terminal theme they follow changes.
    pub fn preserve_editor(&mut self, options: &mut Preferences) -> Result<()> {
        if options.editor_theme == FOLLOW && self.modified(options, Layer::Editor) {
            let name = self.unique(&self.base(options, Layer::Editor).name);
            self.save_copy(options, Layer::Editor, name)?;
        }
        Ok(())
    }
    /// Edited colors become new themes.
    pub fn stage(&mut self, options: &mut Preferences) -> Result<()> {
        for l in [Layer::Editor, Layer::Terminal, Layer::Ui] {
            if self.modified(options, l) {
                let name = self.unique(&self.base(options, l).name);
                self.save_copy(options, l, name)?;
            }
        }
        Ok(())
    }
    /// Go back to the default theme of a layer.
    pub fn reset(&mut self, options: &mut Preferences, l: Layer) -> Result<()> {
        if l == Layer::Terminal {
            self.preserve_editor(options)?;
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
            self.preserve_editor(options)?;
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
            self.preserve_editor(options)?;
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
    pub fn save(&mut self, settings: &Preferences) -> Result<()> {
        // Write the referenced files before changing settings, then retire unused files.
        for (id, f) in &self.users {
            if let Some((_, prior)) = self.original.iter_mut().find(|(key, _)| key == id) {
                // Another theme took the name of a deleted one.
                if prior != f {
                    let file = path(&f.name)?;
                    let unchanged = Family::read(&file).is_ok_and(|saved| saved == *prior);
                    f.write(&file, unchanged)?;
                    *prior = f.clone();
                }
            } else {
                f.write(&path(&f.name)?, false)?;
                self.original.push((id.clone(), f.clone()));
            }
        }
        settings.save().map_err(|e| {
            anyhow::anyhow!(msg(
                "Check write access to gladterm/settings.json. {}",
                &[&e]
            ))
        })?;
        for (id, old) in &self.original {
            if self.get(id).is_none() {
                old.retire(&path(&old.name)?)?;
            }
        }
        self.original = self.users.clone();
        Ok(())
    }
}
impl Family {
    // Keep a file that someone edited after Settings read it.
    fn retire(&self, file: &Path) -> Result<()> {
        if Self::read(file).is_ok_and(|saved| saved == *self) {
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

        mine.retire(&file)?;
        assert_eq!(Family::read(&file)?, *other);
        fs::write(&file, "{")?;
        other.retire(&file)?;
        assert!(file.exists());
        other.write(&file, true)?;
        other.retire(&file)?;
        assert!(!file.exists());
        other.retire(&file)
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
