//! Window-local display preferences. Canonical frames stay unchanged for
//! selection, adapters, paste checks and every other controller of this PTY.
pub mod syntax;
use crate::i18n::{Language, msg, tr};
use anyhow::{Context, Result, ensure};
use gpui::{App, SharedString};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color(pub u32);

impl TryFrom<String> for Color {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        let hex = value
            .strip_prefix('#')
            .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| tr("Use #RRGGBB for each color, for example #38bdf8."))?;
        Ok(Self(u32::from_str_radix(hex, 16).unwrap()))
    }
}

impl From<Color> for String {
    fn from(color: Color) -> String {
        format!("#{:06x}", color.0)
    }
}

impl Color {
    pub fn mix(self, other: Self, percent: u32) -> Self {
        let channel = |shift: u32| {
            let a = (self.0 >> shift) & 255;
            let b = (other.0 >> shift) & 255;
            ((a * (100 - percent) + b * percent) / 100) << shift
        };
        Self(channel(16) | channel(8) | channel(0))
    }

    fn luma(self) -> u32 {
        let rgb = self.0;
        (299 * (rgb >> 16) + 587 * ((rgb >> 8) & 255) + 114 * (rgb & 255)) / 1000
    }

    pub fn is_light(self) -> bool {
        self.luma() >= 128
    }

    pub fn ink(self, light: u32) -> u32 {
        if self.is_light() { 0x082439 } else { light }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub accent: Color,
    pub toolbar: Color,
    pub tab: Color,
    pub status: Color,
    pub foreground: Color,
    pub background: Color,
    pub chat: Color,
    pub message: Color,
    pub composer: Color,
    pub input: Color,
    pub ansi: [Color; 16],
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            accent: Color(0x66ccff),
            toolbar: Color(0x181818),
            tab: Color(0x292929),
            status: Color(0x111111),
            foreground: Color(0xeeeeee),
            background: Color(0),
            chat: Color(0),
            message: Color(0x242424),
            composer: Color(0x181818),
            input: Color(0),
            ansi: [
                0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x3b8eea, 0xbc3fbc, 0x11a8cd, 0xe5e5e5,
                0x808080, 0xf14c4c, 0x23d18b, 0xf5f543, 0x6daaff, 0xd670d6, 0x29b8db, 0xffffff,
            ]
            .map(Color),
        }
    }
}

impl Theme {
    pub fn sky() -> Self {
        Self {
            accent: Color(crate::SKY),
            toolbar: Color(0x1b2839),
            tab: Color(0x223146),
            status: Color(0x151f2c),
            foreground: Color(0xd9e2ef),
            background: Color(0x10151e),
            chat: Color(0x111823),
            message: Color(0x213149),
            composer: Color(0x182333),
            input: Color(0x10151e),
            ansi: [
                0x1e2634, 0xf77d87, 0x68d5a5, 0xf2c57c, 0x82aaff, 0xca9bf8, 0x68d4de, 0xd9e2ef,
                0x7d8ba1, 0xff929f, 0x99e2b4, 0xffdb9c, 0x99befd, 0xe2befd, 0x90eeed, 0xffffff,
            ]
            .map(Color),
        }
    }
}

/// Shared interface colors. ANSI entries remain reserved for terminal content.
#[derive(Clone, Copy)]
pub struct UiColors {
    pub warning: u32,
    pub error: u32,
    pub panel: u32,
    pub field: u32,
    pub popup: u32,
    pub control: u32,
    pub border: u32,
    pub selected: u32,
    pub hover: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub accent_hover: u32,
    pub link: u32,
}

impl Theme {
    pub fn light() -> Self {
        Self {
            toolbar: Color(0xeeeeee),
            tab: Color(0xe1e1e1),
            status: Color(0xf5f5f5),
            foreground: Color(0x111111),
            background: Color(0xffffff),
            chat: Color(0xffffff),
            message: Color(0xeaeaea),
            composer: Color(0xf5f5f5),
            input: Color(0xffffff),
            ..Self::sky_light()
        }
    }

    pub fn sky_light() -> Self {
        Self {
            accent: Color(0x0369b1),
            toolbar: Color(0xe3effb),
            tab: Color(0xd6e5f5),
            status: Color(0xeff5fb),
            foreground: Color(0x193249),
            background: Color(0xffffff),
            chat: Color(0xf7fbff),
            message: Color(0xdceeff),
            composer: Color(0xebf3fc),
            input: Color(0xffffff),
            ansi: [
                0x182b40, 0xb02c42, 0x126b43, 0x815600, 0x145cb5, 0x8e339e, 0x086877, 0x4b6079,
                0x61758c, 0xcf3152, 0x067945, 0x995900, 0x1d63cf, 0x973bba, 0x087689, 0x52667c,
            ]
            .map(Color),
        }
    }

    fn deserialize_light<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        // Fill omitted light colors before Serde can apply Theme's dark defaults.
        let overrides = serde_json::Map::deserialize(input)?;
        let mut palette = serde_json::json!(Self::light());
        palette.as_object_mut().unwrap().extend(overrides);
        Self::deserialize(palette).map_err(serde::de::Error::custom)
    }

    pub fn ui(&self) -> UiColors {
        let base = self.status;
        let text = if self.foreground.luma().abs_diff(base.luma()) >= 110 {
            self.foreground
        } else {
            Color(base.ink(0xf4f8ff))
        };
        let accent = self.accent;
        let on_accent = accent.ink(0xffffff);
        let link = if accent.luma().abs_diff(base.luma()) >= 85 {
            accent
        } else {
            accent.mix(text, 70)
        };
        UiColors {
            warning: if base.is_light() { 0x8c4a03 } else { 0xffd69a },
            error: if base.is_light() { 0xaa263a } else { 0xffb2b5 },
            panel: base.0,
            field: self.background.0,
            popup: self.toolbar.0,
            control: self.tab.0,
            border: base.mix(text, 14).0,
            selected: base.mix(accent, 20).0,
            hover: base.mix(accent, 13).0,
            text: text.0,
            muted: base.mix(text, 75).0,
            accent: accent.0,
            on_accent,
            accent_hover: if accent.0 == crate::SKY {
                0x7dd3fc
            } else {
                accent
                    .mix(Color(if on_accent == 0xffffff { 0 } else { 0xffffff }), 18)
                    .0
            },
            link: link.0,
        }
    }

    pub fn get(cx: &App) -> &Self {
        cx.global::<Preferences>().colors()
    }

    pub fn resolve(&self, rgb: u32, slot: Option<u8>) -> u32 {
        match slot {
            Some(i @ 0..=15) => self.ansi[i as usize].0,
            Some(16) => self.foreground.0,
            Some(17) => self.background.0,
            _ => rgb,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    Light,
    #[default]
    Dark,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    pub language: Language,
    pub cjk: crate::fonts::Cjk,
    pub editor_cjk_columns: bool,
    pub auto_spacing: bool,
    pub normalize_spaces: bool,
    pub chinese_punctuation: bool,
    pub font_family: SharedString,
    pub font_fallbacks: [SharedString; 2],
    pub font_size: u8,
    pub font_ligatures: bool,
    pub ui_family: SharedString,
    pub ui_fallbacks: [SharedString; 2],
    pub ui_size: u8,
    pub ui_ligatures: bool,
    pub chat_family: SharedString,
    pub chat_fallbacks: [SharedString; 2],
    pub chat_size: u8,
    pub chat_ligatures: bool,
    pub composer_family: SharedString,
    pub composer_fallbacks: [SharedString; 2],
    pub composer_size: u8,
    pub composer_ligatures: bool,
    pub editor_family: SharedString,
    pub editor_fallbacks: [SharedString; 2],
    pub editor_size: u8,
    pub editor_ligatures: bool,
    pub bar_family: SharedString,
    pub bar_fallbacks: [SharedString; 2],
    pub bar_size: u8,
    pub bar_ligatures: bool,
    pub status_family: SharedString,
    pub status_fallbacks: [SharedString; 2],
    pub status_size: u8,
    pub status_ligatures: bool,
    pub full_width: bool,
    pub editor_wrap: bool,
    pub wheel_lines: u8,
    pub vertical_scrollbars: bool,
    pub background_opacity: u8,
    pub background_blur: bool,
    pub appearance: Appearance,
    pub syntax_theme: syntax::SyntaxTheme,
    pub theme: Theme,
    #[serde(deserialize_with = "Theme::deserialize_light")]
    pub light_theme: Theme,
}
impl gpui::Global for Preferences {}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::default(),
            cjk: Default::default(),
            editor_cjk_columns: false,
            auto_spacing: true,
            normalize_spaces: true,
            chinese_punctuation: false,
            font_fallbacks: Default::default(),
            font_family: crate::fonts::MONO[0].into(),
            font_ligatures: false,
            font_size: 15,
            ui_fallbacks: Default::default(),
            ui_family: crate::fonts::SANS[0].into(),
            ui_ligatures: true,
            ui_size: 15,
            chat_fallbacks: Default::default(),
            chat_family: crate::fonts::SANS[0].into(),
            chat_ligatures: true,
            chat_size: 16,
            composer_fallbacks: Default::default(),
            composer_family: crate::fonts::SANS[0].into(),
            composer_ligatures: true,
            composer_size: 16,
            editor_family: crate::fonts::MONO[0].into(),
            editor_fallbacks: Default::default(),
            editor_ligatures: true,
            editor_size: 15,
            bar_fallbacks: Default::default(),
            bar_family: crate::fonts::SANS[0].into(),
            bar_ligatures: true,
            bar_size: 13,
            status_fallbacks: Default::default(),
            status_family: crate::fonts::MONO[1].into(),
            status_ligatures: true,
            status_size: 15,
            full_width: true,
            editor_wrap: true,
            wheel_lines: 3,
            vertical_scrollbars: true,
            background_opacity: 100,
            background_blur: false,
            appearance: Appearance::default(),
            syntax_theme: syntax::SyntaxTheme::default(),
            theme: Theme::default(),
            light_theme: Theme::light(),
        }
    }
}

/// Scale interface labels without changing PTY cell metrics or icon sizes.
pub fn ui_text(cx: &App, base: f32) -> gpui::Pixels {
    gpui::px(f32::from(cx.global::<Preferences>().ui_size) * base / 15.)
}

impl Preferences {
    pub const BACKGROUND_OPACITY: std::ops::RangeInclusive<u8> = 50..=100;

    pub fn pane_background(&self, color: u32) -> gpui::Rgba {
        let mut background = gpui::rgb(color);
        background.a = f32::from(self.background_opacity) / 100.;
        background
    }

    pub fn window_background(&self) -> gpui::WindowBackgroundAppearance {
        if self.background_opacity == 100 {
            gpui::WindowBackgroundAppearance::Opaque
        } else if self.background_blur {
            gpui::WindowBackgroundAppearance::Blurred
        } else {
            gpui::WindowBackgroundAppearance::Transparent
        }
    }

    pub fn is_light(&self) -> bool {
        self.appearance == Appearance::Light
    }

    pub fn colors(&self) -> &Theme {
        if self.is_light() {
            &self.light_theme
        } else {
            &self.theme
        }
    }

    pub fn colors_mut(&mut self) -> &mut Theme {
        if self.is_light() {
            &mut self.light_theme
        } else {
            &mut self.theme
        }
    }

    fn path() -> Result<PathBuf> {
        Ok(crate::plugin_paths::config_dir()?.join("settings.json"))
    }

    pub fn validate(&self) -> Result<()> {
        for name in [
            &self.font_family,
            &self.ui_family,
            &self.chat_family,
            &self.composer_family,
            &self.editor_family,
            &self.bar_family,
            &self.status_family,
        ]
        .into_iter()
        .chain(
            [
                &self.font_fallbacks,
                &self.ui_fallbacks,
                &self.chat_fallbacks,
                &self.composer_fallbacks,
                &self.editor_fallbacks,
                &self.bar_fallbacks,
                &self.status_fallbacks,
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty()),
        ) {
            ensure!(
                !name.trim().is_empty() && !name.contains(char::is_control),
                tr("Enter a font family on one line.")
            );
        }
        ensure!(
            (12..=24).contains(&self.chat_size)
                && (12..=24).contains(&self.composer_size)
                && (10..=20).contains(&self.bar_size)
                && (10..=20).contains(&self.status_size)
                && (12..=20).contains(&self.ui_size),
            tr(
                "Choose 12–24 px for messages and input, 10–20 for status and 12–20 for the interface."
            )
        );
        ensure!(
            (10..=32).contains(&self.font_size) && (1..=20).contains(&self.wheel_lines),
            tr("Choose font_size from 10 to 32 and wheel_lines from 1 to 20.")
        );
        ensure!(
            Self::BACKGROUND_OPACITY.contains(&self.background_opacity),
            tr("Choose background_opacity from 50 to 100.")
        );
        ensure!(
            (10..=32).contains(&self.editor_size),
            tr("Choose an editor font size from 10 to 32 px.")
        );
        Ok(())
    }

    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let settings = Self::default();
                // Pin only the initial language. Read-only profiles can still open a terminal.
                let initial = serde_json::json!({ "language": settings.language });
                if let Ok(file) = Self::stage(&path, &serde_json::to_vec_pretty(&initial)?) {
                    let _ = file.persist_noclobber(path);
                }
                return Ok(settings);
            }
            Err(e) => {
                return Err(e).with_context(|| msg("Check permissions for {}", &[&path.display()]));
            }
        };
        let settings: Self = serde_json::from_slice(&bytes)
            .with_context(|| msg("Fix JSON in {}", &[&path.display()]))?;
        settings
            .validate()
            .with_context(|| msg("Edit {}", &[&path.display()]))?;
        Ok(settings)
    }

    fn stage(path: &std::path::Path, bytes: &[u8]) -> Result<NamedTempFile> {
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(bytes)?;
        Ok(file)
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        Self::stage(&path, &serde_json::to_vec_pretty(self)?)?.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_background_defaults_to_opaque_and_accepts_50_to_100_percent() {
        let mut p: Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!(p.background_opacity, 100);
        for value in [49, 50, 93, 100, 101] {
            p.background_opacity = value;
            assert_eq!(p.validate().is_ok(), (50..=100).contains(&value));
        }
    }

    #[test]
    fn blur_only_requests_a_compositor_effect_below_full_opacity() {
        use gpui::WindowBackgroundAppearance::{Blurred, Opaque, Transparent};

        let mut p: Preferences = serde_json::from_str(r#"{"background_opacity":90}"#).unwrap();
        assert_eq!(p.window_background(), Transparent);
        p.background_blur = true;
        assert_eq!(p.window_background(), Blurred);
        p.background_opacity = 100;
        assert_eq!(p.window_background(), Opaque);
        p.background_opacity = 95;
        assert_eq!(p.window_background(), Blurred);
    }

    #[test]
    fn switching_modes_preserves_custom_colors() {
        let mut p = Preferences::default();
        p.colors_mut().accent = Color(0xffcc00);
        p.appearance = Appearance::Light;
        assert_eq!(*p.colors(), Theme::light());
        p.colors_mut().accent = Color(0x123456);
        let settings = serde_json::to_string(&p).unwrap();
        let mut restored: Preferences = serde_json::from_str(&settings).unwrap();
        assert_eq!(restored.colors().accent, Color(0x123456));
        restored.appearance = Appearance::Dark;
        assert_eq!(restored.colors().accent, Color(0xffcc00));
    }

    #[test]
    fn colors_are_selected_by_source_not_by_rgb() {
        let prefs: Preferences =
            serde_json::from_str(r##"{"theme":{"foreground":"#00face","background":"#010203"}}"##)
                .unwrap();
        let mut t = prefs.theme;
        t.ansi[7] = Color(0x00baba);
        assert_eq!(t.resolve(0xd9e2ef, Some(7)), 0x00baba);
        assert_eq!(t.resolve(0xd9e2ef, Some(16)), 0x00face);
        assert_eq!(t.resolve(0xd9e2ef, None), 0xd9e2ef);
        assert_eq!(t.resolve(0x10151e, Some(17)), 0x010203);
        assert_eq!(t.resolve(0x10151e, None), 0x10151e);
        assert_eq!(t.accent.0, 0x66ccff);
        for bad in ["#abcdef0", "#+abcde", "red", "123456", "#你好"] {
            assert!(Color::try_from(bad.to_owned()).is_err());
        }
    }
}
