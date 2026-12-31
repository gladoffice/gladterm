//! Window-local display preferences. Canonical frames stay unchanged for
//! selection, adapters, paste checks and every other controller of this PTY.
pub mod exchange;
pub mod file_icons;
mod kept;
pub mod library;
pub mod syntax;
use crate::i18n::{Language, msg, tr};
use crate::sound;
use anyhow::{Context, Result, anyhow, ensure};
use gladterm_control::{
    commands::tab::TabColor,
    permission::{Caller, Policy, Rule, Saved, broken_link},
};
use gpui::{App, SharedString};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};
use tempfile::NamedTempFile;

/// The right to change settings.json, for one writer at a time, also of another
/// desktop process.
pub struct Turn {
    path: PathBuf,
    /// The file at the start. Text editors take no turn, and some network
    /// folders cannot give one.
    before: Option<Vec<u8>>,
    _folder: Option<fs::File>,
    _here: MutexGuard<'static, ()>,
}

impl Turn {
    /// Replace the file unless someone else changed it during this turn.
    fn write(&self, settings: &Preferences) -> Result<()> {
        let mut same = true;
        let written = write_if(&self.path, settings.to_json()?.as_bytes(), true, || {
            // On Windows a program can deny reading for a moment.
            let now = match fs::read(&self.path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                now => now.ok(),
            };
            same = now == self.before;
            Ok(same)
        });
        ensure!(same, busy());
        written
    }
}

fn busy() -> &'static str {
    tr("Another update is in progress. Try again.")
}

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

    /// The mark of a tab on this background.
    pub fn tab_mark(self, color: TabColor) -> Option<Self> {
        let (on_light, on_dark) = match color {
            TabColor::None => return None,
            TabColor::Red => (0xdc2626, 0xf87171),
            TabColor::Yellow => (0xa16207, 0xfacc15),
            TabColor::Green => (0x15803d, 0x4ade80),
            TabColor::Blue => (0x2563eb, 0x60a5fa),
            TabColor::Purple => (0x9333ea, 0xc084fc),
        };
        Some(Self(if self.is_light() { on_light } else { on_dark }))
    }

    /// Background and text of a search match on this background.
    pub fn search_match(self, selected: bool) -> (u32, u32) {
        match (self.is_light(), selected) {
            (false, false) => (0x65502b, 0xffdf8c),
            (false, true) => (0xffdf8c, 0x241900),
            (true, false) => (0xffe9a8, 0x3d2e00),
            (true, true) => (0xf59e0b, 0x1f1300),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
}

/// Shared interface colors. ANSI entries remain reserved for terminal content.
#[derive(Clone, Copy)]
pub struct UiColors {
    pub warning: u32,
    pub error: u32,
    /// A button that ends or discards something. Its text has the color `error`.
    pub danger: u32,
    pub danger_hover: u32,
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
    /// The lines between panes and around each window.
    pub fn divider(&self) -> Color {
        self.tab.mix(self.background, 30)
    }

    /// The bubble of a reply in Chat.
    pub fn reply(&self) -> Color {
        self.chat.mix(self.foreground, 7)
    }

    pub fn ui(&self) -> UiColors {
        self.ui_on(self.status)
    }

    /// The colors of an area with another background, such as a title bar or a
    /// popup in the color of the toolbar.
    pub fn ui_on(&self, base: Color) -> UiColors {
        let text = if self.foreground.luma().abs_diff(base.luma()) >= 110 {
            self.foreground
        } else {
            Color(base.ink(0xf4f8ff))
        };
        let accent = self.accent;
        let on_accent = accent.ink(0xffffff);
        let link = match accent.luma().abs_diff(base.luma()) >= 85 {
            // A little darker, so that it is also legible on a selected row.
            true if base.is_light() => accent.mix(text, 15),
            true => accent,
            false => accent.mix(text, 70),
        };
        UiColors {
            warning: if base.is_light() { 0x864703 } else { 0xffd69a },
            error: if base.is_light() { 0xa6253a } else { 0xffb2b5 },
            danger: if base.is_light() { 0xf8dde0 } else { 0x432733 },
            danger_hover: if base.is_light() { 0xf2c9ce } else { 0x61313a },
            panel: base.0,
            field: self.background.0,
            popup: self.toolbar.0,
            control: self.tab.0,
            border: base.mix(text, 14).0,
            selected: base.mix(accent, 18).0,
            hover: base.mix(accent, 13).0,
            text: text.0,
            muted: base.mix(text, 80).0,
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
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    Light,
    #[default]
    Dark,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorShape {
    SolidBlock,
    HollowBlock,
    VerticalBar,
}

impl CursorShape {
    pub const ALL: [Self; 3] = [Self::SolidBlock, Self::HollowBlock, Self::VerticalBar];
}

/// The least contrast between the text of a program and its background.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MinimumContrast {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "3")]
    Low,
    #[serde(rename = "4.5")]
    Medium,
    #[serde(rename = "7")]
    High,
}

impl MinimumContrast {
    pub const ALL: [Self; 4] = [Self::Off, Self::Low, Self::Medium, Self::High];

    pub fn ratio(self) -> Option<f32> {
        match self {
            Self::Off => None,
            Self::Low => Some(3.),
            Self::Medium => Some(4.5),
            Self::High => Some(7.),
        }
    }
}

/// Which engine of the service interprets the output of a new session.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerminalEngine {
    LibGhostty,
    Alacritty,
}

impl TerminalEngine {
    pub const ALL: [Self; 2] = [Self::LibGhostty, Self::Alacritty];
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClosePolicy {
    Ask,
    Keep,
    End,
}

impl ClosePolicy {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Keep, Self::End];
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    /// Editors read it. GladTerm only keeps it.
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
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
    pub pane_family: SharedString,
    pub pane_fallbacks: [SharedString; 2],
    pub pane_size: u8,
    pub pane_ligatures: bool,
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
    /// Agents with a terminal never show Chat.
    pub chat_disabled: bool,
    /// Without the lines that an agent shows below the message field.
    pub chat_hide_status: bool,
    /// Messages show their buttons without the pointer over them.
    pub chat_buttons: bool,
    /// Your messages stand on the left, like the replies.
    pub chat_one_side: bool,
    /// Bubbles are as wide as the chat.
    pub chat_wide_bubbles: bool,
    pub editor_wrap: bool,
    pub cursor_shape: CursorShape,
    pub always_blink: bool,
    pub minimum_contrast: MinimumContrast,
    pub terminal_engine: TerminalEngine,
    pub close_tab: ClosePolicy,
    pub close_window: ClosePolicy,
    pub confirm_running: bool,
    pub restore_layout: bool,
    pub resume_agents: bool,
    pub restore_windows: bool,
    pub remember_window: bool,
    pub default_sidebar: bool,
    pub right_click_copy_paste: bool,
    pub ctrl_v_paste: bool,
    pub ctrl_c_copy: bool,
    pub program_copy: bool,
    /// Read by the launcher of a new Bash or Zsh, not by the desktop.
    pub shell_marks: bool,
    pub wheel_lines: u8,
    pub plugin_strip_height: u8,
    /// Popups only. The list collects them in any case.
    pub popup_notifications: bool,
    pub notification_request: bool,
    /// See `sound::Source::named`.
    pub notification_sound: String,
    /// Linux docks count what the desktop keeps in its list.
    pub notification_badge: bool,
    pub screenshot_folder: String,
    pub check_updates: bool,
    // The service reads these too, see `gladterm_control::permission::Policy`.
    pub agent_layout: Rule,
    pub agent_read: Rule,
    pub agent_input: Rule,
    pub agent_manage: Rule,
    pub agent_permissions: Vec<Saved>,
    /// Folders in `plugins/` that may run, in the order of their areas.
    pub enabled_plugins: Vec<String>,
    /// The plugin that the user chose for a part of the window. Without a name
    /// GladTerm draws the part.
    pub plugin_parts: BTreeMap<String, String>,
    pub vertical_scrollbars: bool,
    pub background_opacity: u8,
    pub background_blur: bool,
    pub appearance: Appearance,
    pub color_scheme: String,
    pub terminal_theme: String,
    pub editor_theme: String,
    pub file_icons: String,
    /// How new Files panes show folders.
    pub files: crate::views::Look,
    pub use_scheme_background: bool,
    #[serde(skip, default = "library::defaults")]
    pub paint: [library::Parts; 2],
    #[serde(skip)]
    pub kept: kept::Entries,
    /// The file could not be read at the start. These values never go into one.
    #[serde(skip)]
    pub temporary: bool,
}
impl gpui::Global for Preferences {}

/// Shown once, over the first terminal the user sees.
pub struct LoadNotice(pub String);
impl gpui::Global for LoadNotice {}
impl LoadNotice {
    pub fn add(message: &str, cx: &mut App) {
        let text = if cx.has_global::<Self>() {
            format!("{}\n{message}", cx.remove_global::<Self>().0)
        } else {
            message.to_owned()
        };
        cx.set_global(Self(text));
    }
}
pub const DEFAULT_FONT_SIZE: u8 = 14;

impl Default for Preferences {
    fn default() -> Self {
        let policy = Policy::default();
        Self {
            schema: None,
            language: Language::default(),
            cjk: Default::default(),
            editor_cjk_columns: false,
            auto_spacing: true,
            normalize_spaces: true,
            chinese_punctuation: false,
            font_fallbacks: Default::default(),
            font_family: crate::fonts::MONO[0].into(),
            font_ligatures: false,
            font_size: DEFAULT_FONT_SIZE,
            ui_fallbacks: Default::default(),
            ui_family: crate::fonts::SANS[0].into(),
            ui_ligatures: true,
            ui_size: DEFAULT_FONT_SIZE,
            pane_fallbacks: Default::default(),
            pane_family: crate::fonts::SANS[0].into(),
            pane_ligatures: true,
            pane_size: 14,
            chat_fallbacks: Default::default(),
            chat_family: crate::fonts::SANS[0].into(),
            chat_ligatures: true,
            chat_size: DEFAULT_FONT_SIZE,
            composer_fallbacks: Default::default(),
            composer_family: crate::fonts::SANS[0].into(),
            composer_ligatures: true,
            composer_size: DEFAULT_FONT_SIZE,
            editor_family: crate::fonts::MONO[0].into(),
            editor_fallbacks: Default::default(),
            editor_ligatures: true,
            editor_size: DEFAULT_FONT_SIZE,
            bar_fallbacks: Default::default(),
            bar_family: crate::fonts::SANS[0].into(),
            bar_ligatures: true,
            bar_size: 12,
            status_fallbacks: Default::default(),
            status_family: crate::fonts::MONO[1].into(),
            status_ligatures: true,
            status_size: DEFAULT_FONT_SIZE,
            full_width: true,
            chat_disabled: false,
            chat_hide_status: false,
            chat_buttons: false,
            chat_one_side: false,
            chat_wide_bubbles: false,
            editor_wrap: true,
            cursor_shape: CursorShape::SolidBlock,
            always_blink: false,
            minimum_contrast: MinimumContrast::Medium,
            terminal_engine: TerminalEngine::LibGhostty,
            close_tab: ClosePolicy::Ask,
            close_window: ClosePolicy::Ask,
            confirm_running: true,
            restore_layout: true,
            resume_agents: true,
            restore_windows: false,
            remember_window: true,
            default_sidebar: false,
            right_click_copy_paste: false,
            ctrl_v_paste: false,
            ctrl_c_copy: false,
            program_copy: true,
            shell_marks: true,
            wheel_lines: 3,
            plugin_strip_height: 48,
            popup_notifications: true,
            notification_request: false,
            notification_sound: sound::DEFAULT.into(),
            notification_badge: true,
            screenshot_folder: String::new(),
            check_updates: true,
            agent_layout: policy.layout,
            agent_read: policy.read,
            agent_input: policy.input,
            agent_manage: policy.manage,
            agent_permissions: policy.saved,
            enabled_plugins: vec![],
            plugin_parts: BTreeMap::new(),
            vertical_scrollbars: true,
            background_opacity: 100,
            background_blur: false,
            appearance: Appearance::default(),
            color_scheme: library::Layer::Ui.default_id().into(),
            terminal_theme: library::Layer::Terminal.default_id().into(),
            editor_theme: library::Layer::Editor.default_id().into(),
            file_icons: file_icons::DEFAULT.into(),
            files: Default::default(),
            use_scheme_background: true,
            paint: library::defaults(),
            kept: Default::default(),
            temporary: false,
        }
    }
}

pub fn ui_text(cx: &App) -> gpui::Pixels {
    gpui::px(cx.global::<Preferences>().ui_size.into())
}

pub fn pane_text(cx: &App) -> gpui::Pixels {
    gpui::px(cx.global::<Preferences>().pane_size.into())
}

pub fn terminal_text(cx: &App) -> gpui::Pixels {
    gpui::px(cx.global::<Preferences>().font_size.into())
}

/// Scale layout widths and breakpoints, never the glyphs inside them.
pub fn ui_width(cx: &App, width: f32) -> gpui::Pixels {
    ui_text(cx) * (width / 16.)
}

/// Write a whole file or nothing. A link stays, and its file changes.
pub(crate) fn write(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    write_if(path, bytes, replace, || Ok(true))
}

/// The disk can be slow, so ask again right before the file appears, each time if
/// that takes several attempts.
pub(crate) fn write_if(
    path: &Path,
    bytes: &[u8],
    replace: bool,
    mut wanted: impl FnMut() -> io::Result<bool>,
) -> Result<()> {
    let linked;
    let path = if path.is_symlink() {
        linked = crate::platform::files::canonicalize(path)
            .with_context(|| msg("Check permissions for {}", &[&path.display()]))?;
        &linked
    } else {
        path
    };
    // A rename would replace a file that its owner made read-only.
    if replace && path.metadata().is_ok_and(|m| m.permissions().readonly()) {
        anyhow::bail!(msg("Check permissions for {}", &[&path.display()]));
    }
    let file = Preferences::stage(path, bytes)?;
    let mut check = || match wanted()? {
        true => Ok(()),
        false => Err(io::Error::other("Canceled.")),
    };
    if replace {
        crate::platform::files::publish_if(file, path, check)?;
    } else {
        check()?;
        file.persist_noclobber(path)?;
    }
    Ok(())
}

/// Tell agents that open the settings folder about the commands. Only a new
/// folder gets these files, so that a deleted one does not return.
fn point_agents(dir: &Path) {
    for (name, text) in [
        ("AGENTS.md", include_str!("theme/agents.md")),
        ("CLAUDE.md", "@AGENTS.md\n"),
    ] {
        if let Ok(mut file) = fs::File::create_new(dir.join(name)) {
            let _ = file.write_all(text.as_bytes());
        }
    }
}

/// The saved settings, what is wrong with their themes and with entries that
/// were set aside.
pub(crate) type Loaded = (Preferences, Option<String>, Option<anyhow::Error>);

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

    pub fn path() -> Result<PathBuf> {
        Ok(crate::plugin_paths::config_dir()?.join("settings.json"))
    }

    pub fn validate(&self) -> Result<()> {
        for name in [
            &self.font_family,
            &self.ui_family,
            &self.pane_family,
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
                &self.pane_fallbacks,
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
            [
                self.chat_size,
                self.composer_size,
                self.bar_size,
                self.status_size,
                self.ui_size,
                self.pane_size,
            ]
            .into_iter()
            .all(|size| (10..=24).contains(&size)),
            tr("Choose 10–24 px for interface, tool pane, Chat, input and status text.")
        );
        ensure!(
            (10..=32).contains(&self.font_size) && (1..=20).contains(&self.wheel_lines),
            tr("Choose font_size from 10 to 32 and wheel_lines from 1 to 20.")
        );
        ensure!(
            (24..=96).contains(&self.plugin_strip_height),
            tr("Choose a plugin strip height from 24 to 96 px.")
        );
        ensure!(
            Self::BACKGROUND_OPACITY.contains(&self.background_opacity),
            tr("Choose background_opacity from 50 to 100.")
        );
        ensure!(
            (10..=32).contains(&self.editor_size),
            tr("Choose an editor font size from 10 to 32 px.")
        );
        ensure!(
            self.notification_sound == sound::OFF
                || sound::Source::named(&self.notification_sound).is_some(),
            tr(
                "Choose a built-in sound or the absolute path of a WAV, MP3, OGG, FLAC or AIFF file."
            )
        );
        Ok(())
    }

    /// Drop the lasting permissions of a plugin and return them.
    pub fn forget_plugin(&mut self, id: &str) -> Vec<Saved> {
        let own = |saved: &mut Saved| Caller::id_of(&saved.agent) == Some(id);
        self.agent_permissions.extract_if(.., own).collect()
    }

    /// Add an "Always allow" answer.
    pub fn allow(&mut self, saved: &Saved) {
        if !self.agent_permissions.contains(saved) {
            self.agent_permissions.push(saved.clone());
        }
    }

    /// Hold this from reading the file until it is written, so that a save never
    /// brings back what another window or a background task has just changed.
    pub fn turn(path: &Path) -> Result<Turn> {
        static WRITING: Mutex<()> = Mutex::new(());
        let here = WRITING.lock().unwrap();
        let folder = Self::lock_folder(path)?;
        Ok(Turn {
            path: path.to_owned(),
            before: fs::read(path).ok(),
            _folder: folder,
            _here: here,
        })
    }

    /// Others hold it only while they save, so fail if one takes longer. `None`
    /// if the folder is missing or cannot lock, as in some network homes. Saving
    /// still works there.
    fn lock_folder(path: &Path) -> Result<Option<fs::File>> {
        use crate::platform::files::{canonicalize, lock_file};
        let folder = path.parent().and_then(|dir| canonicalize(dir).ok());
        let Some(file) = folder.and_then(|dir| lock_file(&dir).ok()) else {
            return Ok(None);
        };
        for _ in 0..50 {
            match file.try_lock() {
                Ok(()) => return Ok(Some(file)),
                Err(fs::TryLockError::Error(_)) => return Ok(None),
                Err(fs::TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
        Err(anyhow!(busy()))
    }

    /// Change the settings in this file and nothing else there. Without a file
    /// the values `in_use` count.
    pub fn change(path: &Path, in_use: Self, edit: impl FnOnce(&mut Self)) -> Result<Self> {
        let turn = Self::turn(path)?;
        let old = Self::read_from(path)?.map_or_else(|| in_use.lasting(), |(old, ..)| old);
        let mut new = old.clone();
        edit(&mut new);
        if new != old {
            turn.write(&new)?;
        }
        Ok(new)
    }

    /// The saved settings, or the defaults without a file.
    pub fn load() -> Result<Self> {
        Ok(Self::read()?.map_or_else(Self::default, |(settings, ..)| settings))
    }

    /// The saved settings. Without a file the values in use count, not the
    /// defaults, because a change of the file applies to all windows.
    pub fn saved_or(in_use: impl FnOnce() -> Self) -> Result<Self> {
        Ok(Self::read()?.map_or_else(|| in_use().lasting(), |(settings, ..)| settings))
    }

    /// Change the saved settings and keep what other windows and programs saved.
    pub fn save_change(cx: &gpui::App, change: impl FnOnce(&mut Self)) -> Result<(), String> {
        Self::path()
            .and_then(|path| Self::change(&path, cx.global::<Self>().clone(), change))
            .map(drop)
            .map_err(|e| msg("Check write access to gladterm/settings.json. {}", &[&e]))
    }

    fn lasting(self) -> Self {
        if self.temporary {
            Self::default()
        } else {
            self
        }
    }

    /// Load at startup. A window opens in any case, so that people see what is
    /// wrong. Every save reads the file first and does not replace it then.
    pub fn start() -> (Self, Option<String>) {
        Self::or_defaults(Self::load_or_create())
    }

    fn or_defaults(loaded: Result<Self>) -> (Self, Option<String>) {
        match loaded {
            Ok(settings) => (settings, None),
            Err(e) => {
                // The file could have turned these off.
                let settings = Self {
                    check_updates: false,
                    resume_agents: false,
                    temporary: true,
                    ..Self::default()
                };
                (settings, Some(format!("{e:#}")))
            }
        }
    }

    /// This is the only place that creates the file.
    fn load_or_create() -> Result<Self> {
        if let Some((settings, ..)) = Self::read()? {
            return Ok(settings);
        }
        let path = Self::path()?;
        ensure!(
            !path.parent().is_some_and(broken_link),
            msg("Check permissions for {}", &[&path.display()])
        );
        let settings = Self::default();
        // Pin only the initial language. Read-only profiles can still open a terminal.
        let initial = serde_json::json!({ "language": settings.language });
        let dir = path.parent().filter(|dir| !dir.exists());
        if let Ok(file) = Self::stage(&path, &serde_json::to_vec_pretty(&initial)?) {
            let _ = file.persist_noclobber(&path);
        }
        if let Some(dir) = dir {
            point_agents(dir);
        }
        Ok(settings)
    }

    fn strict(bytes: &[u8], name: &str) -> Result<Self> {
        // Serde would also read the settings from a list.
        let settings: serde_json::Result<Self> = if bytes.trim_ascii_start().starts_with(b"{") {
            serde_json::from_slice(bytes)
        } else {
            Err(serde::de::Error::custom("expected an object"))
        };
        let settings =
            settings.map_err(|e| anyhow!("{} · {e}", msg("Fix JSON in {}", &[&name])))?;
        settings
            .validate()
            .map_err(|e| anyhow!("{} · {e}", msg("Edit {}", &[&name])))?;
        Ok(settings)
    }

    fn check(entries: Map<String, Value>) -> Result<Self> {
        let settings: Self = serde_json::from_value(entries.into())?;
        settings.validate()?;
        Ok(settings)
    }

    /// Read a settings file, also one of a newer version. What does not fit is
    /// kept aside and counts as missing. The error is about the first of it.
    pub fn parse(bytes: &[u8], name: &str) -> Result<(Self, Option<anyhow::Error>)> {
        let error = match Self::strict(bytes, name) {
            Ok(settings) => return Ok((settings, None)),
            Err(e) => e,
        };
        let Ok(mut entries) = serde_json::from_slice::<Map<String, Value>>(bytes) else {
            return Err(error);
        };
        let kept = kept::Entries::split(&mut entries, &|entry| Self::check(entry).is_ok());
        // The map has only the last of two equal keys. The service refuses a
        // rule that is there twice.
        if kept.0.is_empty() || serde_json::from_slice::<Policy>(bytes).is_err() {
            return Err(error);
        }
        let fallback = Self::fallback();
        for (key, kept) in &kept.0 {
            if matches!(kept, kept::Kept::Whole(_)) && !fallback[key].is_null() {
                entries.insert(key.clone(), fallback[key].clone());
            }
        }
        let mut settings = Self::check(entries)?;
        settings.kept = kept;
        Ok((settings, Some(error)))
    }

    /// What counts instead of a value that is kept aside. A rule for agents
    /// refuses then, as in the service.
    fn fallback() -> Value {
        let settings = Self {
            agent_layout: Rule::Deny,
            agent_read: Rule::Deny,
            agent_input: Rule::Deny,
            agent_manage: Rule::Deny,
            ..Self::default()
        };
        serde_json::to_value(settings).unwrap()
    }

    /// Read an edit of these settings. What was kept aside before can stay.
    pub fn parse_edit(&self, text: &str) -> Result<Self> {
        let (edited, error) = Self::parse(text.as_bytes(), "settings.json")?;
        edited.check_new(self, error)?;
        Ok(edited)
    }

    /// Fail if something is kept aside that the old settings did not have. It
    /// is probably a mistake. `error` comes from reading the new ones.
    pub fn check_new(&self, old: &Self, error: Option<anyhow::Error>) -> Result<()> {
        let new = self.kept.since(&old.kept);
        match (Self::notice(&new), error) {
            (Some(_), Some(error)) if old.kept.0.is_empty() => Err(error),
            // The error could be about an older entry.
            (Some(notice), _) => Err(anyhow!(notice)),
            _ => Ok(()),
        }
    }

    /// Say which entries of the file do not count, and why if they are known.
    pub fn kept_notice(&self) -> Option<String> {
        Self::notice(&self.kept)
    }

    fn notice(entries: &kept::Entries) -> Option<String> {
        if entries.0.is_empty() {
            return None;
        }
        let known = Self::fallback();
        let mut names = entries.names();
        for name in &mut names {
            if let Some(kept::Kept::Whole(value)) = entries.0.get(&*name)
                && !known[&*name].is_null()
                && let Err(e) = Self::check(Map::from_iter([(name.clone(), value.clone())]))
            {
                *name = format!("{name} ({e})");
            }
        }
        Some(msg(
            "This version does not use these entries in settings.json: {}. They stay in the file.",
            &[&names.join(", ")],
        ))
    }

    /// A choice replaces what is kept aside for this setting. An agent cannot
    /// drop a rule for agents that way.
    pub fn choose(&mut self, key: &str, agent: bool) {
        if !(agent && key.starts_with("agent_")) {
            self.kept.0.remove(key);
        }
    }

    /// The content of settings.json.
    pub fn to_json(&self) -> serde_json::Result<String> {
        if self.kept.0.is_empty() {
            return serde_json::to_string_pretty(self);
        }
        let mut all = serde_json::to_value(self)?;
        if let Value::Object(entries) = &mut all {
            self.kept.put_back(entries, &Self::fallback());
        }
        serde_json::to_string_pretty(&all)
    }

    /// `None` without a file.
    pub fn read() -> Result<Option<Loaded>> {
        Self::read_from(&Self::path()?)
    }

    pub fn read_from(path: &Path) -> Result<Option<Loaded>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(e).with_context(|| msg("Check permissions for {}", &[&path.display()]));
            }
        };
        let (mut settings, error) = Self::parse(&bytes, &path.display().to_string())?;
        let problem = settings.load_themes();
        Ok(Some((settings, problem, error)))
    }

    fn stage(path: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
        // The root folder has no parent.
        let dir = path
            .parent()
            .with_context(|| tr("Enter an absolute file path."))?;
        fs::create_dir_all(dir)?;
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(bytes)?;
        Ok(file)
    }

    pub fn save(&self, turn: &Turn) -> Result<()> {
        turn.write(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrade_preserves_settings_and_never_promotes_a_bad_permission() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let alpha = br#"{"font_size":19,"agent_input":"deny","agent_permissions":[{"agent":"demo","level":"read"}]}"#;
        let load = || Preferences::read_from(&path).map(|p| p.unwrap().0);
        fs::write(&path, alpha)?;
        let mut settings = load()?;
        assert_eq!(settings.font_size, 19);
        assert_eq!(settings.agent_input, Rule::Deny);
        assert_eq!(settings.agent_permissions.len(), 1);
        assert!(!settings.notification_request && settings.enabled_plugins.is_empty());
        settings.notification_request = true;
        settings.enabled_plugins.push("demo".into());
        let mut data = serde_json::to_value(settings)?;
        data["future"] = serde_json::json!({"nested": [1, 2]});
        data["wheel_lines"] = "many".into();
        data["agent_read"] = 12.into();
        data["agent_permissions"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"agent": "other", "level": "read", "scope": "local"}));
        fs::write(&path, data.to_string())?;
        let mut settings = load()?;
        assert_eq!(settings.agent_read, Rule::Deny);
        assert_eq!(settings.agent_permissions.len(), 1);
        settings.font_size += 1;
        write(&path, settings.to_json()?.as_bytes(), true)?;
        data["font_size"] = 20.into();
        assert_eq!(serde_json::from_slice::<Value>(&fs::read(&path)?)?, data);
        assert_eq!(Policy::load(dir.path()).saved, settings.agent_permissions);
        for bad in [b"".as_slice(), b"broken", &alpha[..23], b"[]"] {
            fs::write(&path, bad)?;
            let (temporary, warning) = Preferences::or_defaults(load());
            assert!(warning.is_some() && !temporary.resume_agents && !temporary.check_updates);
            assert_eq!(Policy::load(dir.path()).layout, Rule::Deny);
            assert_eq!(fs::read(&path)?, bad);
        }
        fs::write(&path, alpha)?;
        let mut mode = path.metadata()?.permissions();
        mode.set_readonly(true);
        fs::set_permissions(&path, mode)?;
        assert_eq!(load()?.font_size, 19);
        assert!(write(&path, settings.to_json()?.as_bytes(), true).is_err());
        assert_eq!(fs::read(&path)?, alpha);
        Ok(())
    }

    #[test]
    fn a_plugin_loses_only_its_own_permissions() {
        let saved = |agent: &str| Saved {
            agent: agent.into(),
            level: gladterm_control::permission::Level::Read,
        };
        let others = vec![saved("cat"), saved("plugin:cat2"), saved("claude")];
        let mut settings = Preferences {
            agent_permissions: [vec![saved("plugin:cat")], others.clone()].concat(),
            ..Preferences::default()
        };
        assert_eq!(settings.forget_plugin("cat"), [saved("plugin:cat")]);
        assert_eq!(settings.agent_permissions, others);
        assert!(settings.forget_plugin("cat").is_empty());
    }

    #[test]
    fn a_save_never_brings_back_permissions_that_were_just_revoked() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let saved = Saved {
            agent: "plugin:cat".into(),
            level: gladterm_control::permission::Level::Read,
        };
        Preferences::change(&path, Preferences::default(), |p| p.allow(&saved))?;
        let turn = Preferences::turn(&path)?;
        let mut window = Preferences::read_from(&path)?.unwrap().0;
        assert_eq!(window.agent_permissions, [saved]);
        let place = path.clone();
        let installer = std::thread::spawn(move || {
            Preferences::change(&place, Preferences::default(), |p| {
                p.forget_plugin("cat");
            })
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        window.wheel_lines = 7;
        fs::write(&path, window.to_json()?)?;
        drop(turn);
        installer.join().unwrap()?;
        let last = Preferences::read_from(&path)?.unwrap().0;
        assert_eq!((last.agent_permissions, last.wheel_lines), (vec![], 7));
        // Nothing to change writes nothing.
        fs::write(&path, "{}")?;
        Preferences::change(&path, Preferences::default(), |_| ())?;
        assert_eq!(fs::read(&path)?, b"{}");
        Ok(())
    }

    #[test]
    fn two_desktops_never_undo_the_changes_of_each_other() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let on = |id: &str| {
            let id = id.to_owned();
            move |p: &mut Preferences| p.enabled_plugins.push(id)
        };
        Preferences::change(&path, Preferences::default(), on("cat"))?;
        // Another process has only the lock of the folder.
        let other = crate::platform::files::lock_file(dir.path())?;
        other.lock()?;
        let mut theirs = Preferences::read_from(&path)?.unwrap().0;
        let place = path.clone();
        let here = std::thread::spawn(move || {
            Preferences::change(&place, Preferences::default(), on("dog"))
        });
        std::thread::sleep(std::time::Duration::from_millis(200));
        theirs.enabled_plugins.clear();
        fs::write(&path, theirs.to_json()?)?;
        drop(other);
        here.join().unwrap()?;
        let last = Preferences::read_from(&path)?.unwrap().0;
        assert_eq!(last.enabled_plugins, ["dog"]);
        // One that hangs can still write. Say so soon and leave the file alone.
        let hangs = crate::platform::files::lock_file(dir.path())?;
        hangs.lock()?;
        let before = fs::read(&path)?;
        assert!(Preferences::change(&path, Preferences::default(), on("cat")).is_err());
        assert_eq!(fs::read(&path)?, before);
        Ok(())
    }

    #[test]
    fn a_file_that_changed_during_the_turn_stays() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        fs::write(&path, "{}")?;
        let turn = Preferences::turn(&path)?;
        // A text editor takes no lock.
        fs::write(&path, r#"{"wheel_lines":7}"#)?;
        assert!(Preferences::default().save(&turn).is_err());
        assert_eq!(fs::read(&path)?, br#"{"wheel_lines":7}"#);
        drop(turn);
        Preferences::default().save(&Preferences::turn(&path)?)?;
        assert_ne!(fs::read(&path)?, br#"{"wheel_lines":7}"#);
        Ok(())
    }

    #[test]
    fn settings_of_a_newer_version_load_and_stay_in_the_file() {
        let newer = serde_json::json!({
            "font_size": 16,
            "future": {"depth": 2},
            "empty": {},
            "cursor_shape": "laser",
            "wheel_lines": 900,
            "agent_layout": "never",
            "agent_read": "allow",
            "agent_permissions": [{"agent": "a", "level": "read"}, {"agent": "b", "level": "new"}],
            "files": {"hidden": true, "mode": "galaxy", "depth": 2},
        });
        let read = |value: &Value| {
            Preferences::parse(value.to_string().as_bytes(), "settings.json").unwrap()
        };
        let (mut settings, error) = read(&newer);
        assert!(error.is_some());
        let default = Preferences::default();
        assert_eq!((settings.font_size, settings.wheel_lines), (16, 3));
        assert!(settings.cursor_shape == default.cursor_shape);
        assert!(settings.files.hidden && settings.files.mode == default.files.mode);
        // The service decides the same.
        assert!(settings.agent_layout == Rule::Deny && settings.agent_read == Rule::Allow);
        assert_eq!(settings.agent_permissions.len(), 1);
        let notice = settings.kept_notice().unwrap();
        for name in ["files.depth", "files.mode", "future", "wheel_lines"] {
            assert!(notice.contains(name), "{notice}");
        }
        assert!(!notice.contains("font_size (") && notice.contains("wheel_lines ("));

        // Saving another setting loses nothing.
        settings.font_size = 18;
        let saved: Value = serde_json::from_str(&settings.to_json().unwrap()).unwrap();
        for (key, value) in newer.as_object().unwrap() {
            match key.as_str() {
                "font_size" => assert_eq!(saved[key], 18),
                "files" => {
                    let parts = value.as_object().unwrap();
                    assert!(parts.iter().all(|(part, value)| saved[key][part] == *value));
                }
                _ => assert_eq!(saved[key], *value, "{key}"),
            }
        }
        let (again, _) = read(&saved);
        assert!(again == settings);

        // A new choice replaces only its own entry.
        settings.wheel_lines = 7;
        let saved: Value = serde_json::from_str(&settings.to_json().unwrap()).unwrap();
        assert!(saved["wheel_lines"] == 7 && saved["cursor_shape"] == "laser");
    }

    #[test]
    fn a_change_of_a_list_or_a_look_keeps_unknown_parts_and_is_no_mistake() {
        let text = r#"{
            "agent_permissions": [{"agent": "a", "level": "new"}, {"agent": "b", "level": "read"},
                {"agent": "c", "level": "new"}],
            "files": {"mode": "galaxy", "depth": 2, "columns": [["type", 90], ["mood", 80]]}
        }"#;
        let read = |text: &str| Preferences::parse(text.as_bytes(), "settings.json").unwrap();
        let (old, _) = read(text);
        assert_eq!(
            (old.agent_permissions.len(), old.files.columns.len()),
            (1, 1)
        );
        let mut new = old.clone();
        let allowed: Saved = serde_json::from_str(r#"{"agent": "d", "level": "layout"}"#).unwrap();
        new.agent_permissions.push(allowed);
        new.files.mode = crate::views::Look::default().mode;
        new.files.hidden = !old.files.hidden;
        let text = new.to_json().unwrap();
        let saved: Value = serde_json::from_str(&text).unwrap();
        let list = saved["agent_permissions"].as_array().unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(list.iter().filter(|item| item["level"] == "new").count(), 2);
        assert_eq!(saved["files"]["columns"].as_array().unwrap().len(), 2);
        assert_eq!(saved["files"]["depth"], 2);
        let (again, error) = read(&text);
        assert!(again == new);
        again.check_new(&old, error).unwrap();

        // Without one of them there is still nothing new.
        let (fewer, error) = read(r#"{"files": {"depth": 2}}"#);
        fewer.check_new(&old, error).unwrap();
        // Only the new mistake has a name in the error.
        let (wrong, error) = read(r#"{"files": {"depth": 2}, "font_siz": 9}"#);
        let error = wrong.check_new(&old, error).unwrap_err().to_string();
        assert!(
            error.contains("font_siz") && !error.contains("depth"),
            "{error}"
        );
    }

    #[test]
    fn choosing_the_default_replaces_a_value_that_does_not_fit() {
        let text = br#"{"wheel_lines": 900, "agent_read": "never", "future": 1}"#;
        let (mut settings, _) = Preferences::parse(text, "settings.json").unwrap();
        let saved = |settings: &Preferences| -> Value {
            serde_json::from_str(&settings.to_json().unwrap()).unwrap()
        };
        settings.choose("wheel_lines", true);
        settings.choose("agent_read", true);
        let now = saved(&settings);
        assert!(now["wheel_lines"] == 3 && now["agent_read"] == "never" && now["future"] == 1);
        settings.choose("agent_read", false);
        assert_eq!(saved(&settings)["agent_read"], "deny");
    }

    #[test]
    fn a_broken_file_gives_the_defaults_without_update_checks_and_a_reason() {
        let broken = Preferences::parse(b"{", "settings.json").map(|(settings, _)| settings);
        let (settings, error) = Preferences::or_defaults(broken);
        assert!(!settings.check_updates && !settings.resume_agents);
        assert!(settings.font_size == DEFAULT_FONT_SIZE);
        assert!(error.unwrap().contains("settings.json"));
        // The user moved the broken file aside. A new one has the real defaults.
        assert!(settings.lasting() == Preferences::default());
        let in_use = Preferences {
            wheel_lines: 7,
            ..Preferences::default()
        };
        assert_eq!(in_use.lasting().wheel_lines, 7);
    }

    #[test]
    fn mistakes_in_an_edit_are_still_errors() {
        // The last one would turn a refusal into a permission.
        let twice = r#"{"agent_read":"deny","agent_read":"allow"}"#;
        let both = r#"{"future":1,"agent_read":"deny","agent_read":"allow"}"#;
        for broken in ["{", "[]", "7", twice, both] {
            assert!(Preferences::parse(broken.as_bytes(), "settings.json").is_err());
        }
        let default = Preferences::default();
        for wrong in [
            r#"{"font_siz":16}"#,
            r#"{"font_size":9}"#,
            r#"{"files":{"mod":1}}"#,
        ] {
            assert!(default.parse_edit(wrong).is_err(), "{wrong}");
        }
        let text = r#"{"future":1,"font_size":16}"#;
        let (old, _) = Preferences::parse(text.as_bytes(), "settings.json").unwrap();
        // The entry was there before. It can stay or go, but not change.
        assert_eq!(
            old.parse_edit(r#"{"future":1,"font_size":20}"#)
                .unwrap()
                .font_size,
            20
        );
        assert!(old.parse_edit("{}").unwrap().kept.0.is_empty());
        assert!(old.parse_edit(r#"{"future":2}"#).is_err());
        assert!(old.parse_edit(r#"{"future":1,"font_siz":20}"#).is_err());
    }

    #[test]
    fn terminal_background_defaults_to_opaque_and_accepts_50_to_100_percent() {
        let mut p: Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!(p.background_opacity, 100);
        for value in [49, 50, 93, 100, 101] {
            p.background_opacity = value;
            assert_eq!(p.validate().is_ok(), (50..=100).contains(&value));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_changes_and_its_link_stays() {
        let dir = tempfile::tempdir().unwrap();
        let (file, link) = (dir.path().join("dotfiles/a"), dir.path().join("a"));
        fs::create_dir(dir.path().join("dotfiles")).unwrap();
        fs::write(&file, "old").unwrap();
        std::os::unix::fs::symlink("dotfiles/a", &link).unwrap();
        write(&link, b"new", true).unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read(&file).unwrap(), b"new");
        // Without its file nothing replaces the link.
        fs::remove_file(&file).unwrap();
        assert!(write(&link, b"new", true).is_err());
        assert!(link.is_symlink());
    }

    #[test]
    fn notes_for_agents_never_replace_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name| fs::read_to_string(dir.path().join(name)).unwrap();
        fs::write(dir.path().join("CLAUDE.md"), "mine").unwrap();
        point_agents(dir.path());
        assert_eq!(read("CLAUDE.md"), "mine");
        assert!(read("AGENTS.md").contains("gladterm guide"));
    }

    #[test]
    fn a_schema_for_editors_is_kept() {
        let text = r#"{"$schema":"./settings.schema.json"}"#;
        let p: Preferences = serde_json::from_str(text).unwrap();
        let saved = serde_json::to_value(&p).unwrap();
        assert_eq!(saved["$schema"], "./settings.schema.json");
        let saved = serde_json::to_value(Preferences::default()).unwrap();
        assert!(saved.get("$schema").is_none());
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
    fn gladterm_and_github_match_the_editor_background_in_both_modes() {
        let mut p = Preferences {
            use_scheme_background: false,
            ..Preferences::default()
        };
        assert_eq!(p.terminal_theme, "gladterm");
        assert_eq!(p.editor_theme, library::FOLLOW);
        let lib = library::Library::default();
        for id in ["gladterm", "github"] {
            p.select_family(library::Layer::Terminal, id, &lib).unwrap();
            for mode in [Appearance::Dark, Appearance::Light] {
                p.appearance = mode;
                assert_eq!(p.terminal().background, p.code().background);
            }
        }
    }

    #[test]
    fn switching_modes_preserves_editor_choice_and_terminal_ink() {
        let mut p = Preferences {
            use_scheme_background: false,
            ..Preferences::default()
        };
        p.select_family(
            library::Layer::Editor,
            "catppuccin",
            &library::Library::default(),
        )
        .unwrap();
        assert_eq!(p.code().background, Color(0x1e1e2e));
        p.appearance = Appearance::Light;
        assert_eq!(p.code().background, Color(0xeff1f5));
        assert_eq!(p.terminal().background, Color(0xf8fbff));
        p.select_family(library::Layer::Ui, "sky", &library::Library::default())
            .unwrap();
        p.use_scheme_background = true;
        for mode in [Appearance::Light, Appearance::Dark] {
            p.appearance = mode;
            assert_eq!(p.code().background, p.colors().background);
            assert_eq!(p.terminal().background, p.colors().background);
        }
        p.use_scheme_background = false;
        assert_eq!(p.code().background, Color(0x1e1e2e));
    }
    /// WCAG 2.2 asks for 4.5 for text and 3 for marks such as the focus ring.
    #[test]
    fn text_of_every_bundled_theme_is_legible() {
        let light = |color: u32| {
            let channel = |shift: u32| {
                let value = f64::from((color >> shift) & 255) / 255.;
                match value <= 0.04045 {
                    true => value / 12.92,
                    false => ((value + 0.055) / 1.055).powf(2.4),
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0) + 0.05
        };
        let ratio = |a: u32, b: u32| light(a).max(light(b)) / light(a).min(light(b));
        let mut faint = vec![];
        for (id, theme) in &*library::BUILTINS {
            for colors in [theme.light.ui, theme.dark.ui].into_iter().flatten() {
                let ui = colors.ui();
                let popup = colors.ui_on(colors.toolbar);
                let grounds = [ui.panel, ui.field, ui.control, ui.hover, ui.selected];
                let mut pairs = vec![
                    ("on accent", ui.on_accent, ui.accent),
                    ("on accent", ui.on_accent, ui.accent_hover),
                    ("danger", ui.error, ui.danger),
                    ("danger", ui.error, ui.danger_hover),
                    ("popup text", ui.text, ui.popup),
                    ("popup muted", ui.muted, ui.popup),
                    ("popup error", popup.error, ui.popup),
                    ("popup link", popup.link, ui.popup),
                ];
                for ground in grounds {
                    pairs.push(("text", ui.text, ground));
                    pairs.push(("muted", ui.muted, ground));
                    pairs.push(("link", ui.link, ground));
                    pairs.push(("warning", ui.warning, ground));
                    pairs.push(("error", ui.error, ground));
                }
                for (name, ink, ground) in pairs {
                    let ratio = ratio(ink, ground);
                    if ratio < 4.5 {
                        faint.push(format!("{id}: {name} {ink:06x} on {ground:06x} {ratio:.2}"));
                    }
                }
            }
        }
        assert!(faint.is_empty(), "{faint:#?}");
    }

    #[test]
    fn tab_marks_stand_out_from_light_and_dark_tabs() {
        for appearance in [Appearance::Light, Appearance::Dark] {
            let p = Preferences {
                appearance,
                ..Preferences::default()
            };
            let theme = p.colors();
            for surface in [theme.tab, theme.background, theme.chat] {
                assert_eq!(surface.tab_mark(TabColor::None), None);
                for color in &TabColor::ALL[1..] {
                    let mark = surface.tab_mark(*color).unwrap();
                    assert!(mark.luma().abs_diff(surface.luma()) >= 75, "{color:?}");
                    // The tint must not change the color of the title.
                    let tinted = surface.mix(mark, 14);
                    assert_eq!(tinted.is_light(), surface.is_light());
                }
            }
        }
    }
    #[test]
    fn colors_are_selected_by_source_not_by_rgb() {
        let mut t = Preferences::default().terminal();
        t.foreground = Color(0x00face);
        t.background = Color(0x010203);
        t.ansi[7] = Color(0x00baba);
        assert_eq!(t.resolve(0xd9e2ef, Some(7)), 0x00baba);
        assert_eq!(t.resolve(0xd9e2ef, Some(16)), 0x00face);
        assert_eq!(t.resolve(0xd9e2ef, None), 0xd9e2ef);
        assert_eq!(t.resolve(0x10151e, Some(17)), 0x010203);
        assert_eq!(t.resolve(0x10151e, None), 0x10151e);

        for bad in ["#abcdef0", "#+abcde", "red", "123456", "#你好"] {
            assert!(Color::try_from(bad.to_owned()).is_err());
        }
    }
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_settings() {
    let seed = br#"{"font_size":16,"wheel_lines":3}"#;
    crate::platform::mutations::bytes(seed, |data| {
        let result = Preferences::parse(data, "settings.json");
        if data == seed {
            assert_eq!(result.as_ref().unwrap().0.font_size, 16);
        }
        if let Ok((settings, _)) = result {
            settings.validate().unwrap();
            let saved = settings.to_json().unwrap();
            assert!(Preferences::parse(saved.as_bytes(), "settings.json").is_ok());
        }
    });
}
