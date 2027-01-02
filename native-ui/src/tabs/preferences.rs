//! Editing is local to this panel. Saving applies one complete snapshot to
//! the window. Preview never resizes a PTY or mutates a live adapter frame.
mod agents;
pub(super) use agents::{agent_program, check_agent};
pub(super) mod catalog;
use catalog::{Section, Widget};
mod colors;
pub(crate) use colors::{Spectrum, Track};
mod fonts;
pub(crate) use fonts::Families;
mod language;
mod saved;
pub(in crate::tabs) use saved::Saved;
pub(super) mod outside;
pub(super) mod source;
mod themes;

use super::{
    child_window,
    dialog::{Dialog, Outcome, Prompt},
    settings_window::{Page, SettingsWindow},
    toolbar::tip,
};
use crate::speech::Spoken;
use crate::{
    chat_view::{Draft, TextEdit},
    fonts::Cjk,
    grid::Metrics,
    i18n::{Language, msg, set_language, shortcut, tr},
    platform::shortcuts::{self as keys, alt_key},
    sound,
    theme::{
        Appearance, ClosePolicy, Color, CursorShape, MinimumContrast, Preferences, TerminalEngine,
        Theme, UiColors,
    },
    update::Updates,
};
use gpui::{
    App, Context, Div, ElementId, Entity, FontWeight, KeyDownEvent, Modifiers, MouseButton, Role,
    Stateful, Subscription, Task, TextSystem, Window, div, prelude::*, px, rgb,
};
use std::{cell::Cell, ops::RangeInclusive, rc::Rc};

use super::control::ask::{agent_title, kind};
use crate::fonts::Face;
use crate::theme::{
    Turn,
    file_icons::Library as IconLibrary,
    library::{FOLLOW, Layer, Library, Parts},
    syntax::Ink,
};
use crate::views::icons::Icons;
use gladterm_control::permission::Rule;

#[derive(Clone, Copy, PartialEq)]
enum Preview {
    Terminal,
    Chat,
    Editor,
}

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    Theme(Layer),
    Icons,
    Cursor,
    Sound,
    Closing(Control),
    Rule(Control),
    Color,
}

// Every stop on the Tab path. A group of choices or a stepper is one stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Control {
    TerminalTheme,
    EditorTheme,
    UseSchemeBackground,
    ThemeActions,
    Scheme,
    Target,
    Spectrum,
    Hex,
    Language,
    Blur,
    Opacity,
    WheelLines,
    PluginStripHeight,
    CursorShape,
    AlwaysBlink,
    MinimumContrast,
    TerminalEngine,
    CloseTab,
    CloseWindow,
    AgentLayout,
    AgentRead,
    AgentInput,
    AgentManage,
    AgentPermissions,
    ConfirmRunning,
    RestoreLayout,
    ResumeAgents,
    RestoreWindows,
    RememberWindow,
    DefaultSidebar,
    ResetLayout,
    PopupNotifications,
    NotificationRequest,
    NotificationSound,
    PlaySound,
    NotificationBadge,
    ScreenshotFolder,
    ScreenshotReset,
    RightClickCopyPaste,
    CtrlVPaste,
    CtrlCCopy,
    ProgramCopy,
    ShellMarks,
    Mode,
    FileIcons,
    IconActions,
    Scrollbars,
    Wrap,
    Agents,
    Connections,
    Adapters,
    Bindings,
    Indexes,
    About,
    CheckUpdates,
    CheckNow,
    RestartWindow,
    RestartService,
    Face,
    Font,
    FontList,
    SecondFont,
    SecondList,
    ThirdFont,
    ThirdList,
    TerminalSize,
    InterfaceSize,
    PaneSize,
    ChatSize,
    InputSize,
    EditorSize,
    BarSize,
    StatusSize,
    TerminalLigatures,
    InterfaceLigatures,
    PaneLigatures,
    ChatLigatures,
    InputLigatures,
    EditorLigatures,
    BarLigatures,
    StatusLigatures,
    Width,
    ChatDisabled,
    ChatHideStatus,
    ChatButtons,
    ChatOneSide,
    ChatWideBubbles,
    Cjk,
    EditorCjkColumns,
    AutoSpacing,
    NormalizeSpaces,
    Punctuation,
    Reset,
    Cancel,
    Save,
}

impl Control {
    const FIELDS: [Self; 3] = [Self::Font, Self::SecondFont, Self::ThirdFont];
    const LISTS: [Self; 3] = [Self::FontList, Self::SecondList, Self::ThirdList];

    fn font_slot(self) -> Option<usize> {
        Self::FIELDS.iter().position(|&id| id == self)
    }

    fn text_input(self) -> bool {
        self == Self::Hex || self.font_slot().is_some()
    }

    pub(in crate::tabs) fn font_role(self) -> Option<Face> {
        Some(match self {
            Self::TerminalSize | Self::TerminalLigatures => Face::Terminal,
            Self::InterfaceSize | Self::InterfaceLigatures => Face::Interface,
            Self::PaneSize | Self::PaneLigatures => Face::Pane,
            Self::ChatSize | Self::ChatLigatures => Face::Chat,
            Self::InputSize | Self::InputLigatures => Face::Input,
            Self::EditorSize | Self::EditorLigatures => Face::Editor,
            Self::BarSize | Self::BarLigatures => Face::Bar,
            Self::StatusSize | Self::StatusLigatures => Face::Status,
            _ => return None,
        })
    }

    /// GladTerm shows a number on its icon only through the docks of Linux.
    pub(super) fn available(self) -> bool {
        self != Self::NotificationBadge || cfg!(target_os = "linux")
    }

    fn visible(self, face: Option<Face>) -> bool {
        self.available() && self.font_role().is_none_or(|role| Some(role) == face)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Face => "Fonts & layout",
            _ => &self.spec().title,
        }
    }

    /// The settings that are on or off.
    fn flag(self, p: &mut Preferences) -> Option<&mut bool> {
        Some(match self {
            Self::UseSchemeBackground => &mut p.use_scheme_background,
            Self::Blur => &mut p.background_blur,
            Self::TerminalLigatures => &mut p.font_ligatures,
            Self::InterfaceLigatures => &mut p.ui_ligatures,
            Self::PaneLigatures => &mut p.pane_ligatures,
            Self::ChatLigatures => &mut p.chat_ligatures,
            Self::InputLigatures => &mut p.composer_ligatures,
            Self::EditorLigatures => &mut p.editor_ligatures,
            Self::BarLigatures => &mut p.bar_ligatures,
            Self::StatusLigatures => &mut p.status_ligatures,
            Self::EditorCjkColumns => &mut p.editor_cjk_columns,
            Self::AutoSpacing => &mut p.auto_spacing,
            Self::NormalizeSpaces => &mut p.normalize_spaces,
            Self::Punctuation => &mut p.chinese_punctuation,
            Self::ConfirmRunning => &mut p.confirm_running,
            Self::RestoreLayout => &mut p.restore_layout,
            Self::ResumeAgents => &mut p.resume_agents,
            Self::RestoreWindows => &mut p.restore_windows,
            Self::RememberWindow => &mut p.remember_window,
            Self::DefaultSidebar => &mut p.default_sidebar,
            Self::AlwaysBlink => &mut p.always_blink,
            Self::RightClickCopyPaste => &mut p.right_click_copy_paste,
            Self::CtrlVPaste => &mut p.ctrl_v_paste,
            Self::CtrlCCopy => &mut p.ctrl_c_copy,
            Self::ProgramCopy => &mut p.program_copy,
            Self::PopupNotifications => &mut p.popup_notifications,
            Self::NotificationRequest => &mut p.notification_request,
            Self::NotificationBadge => &mut p.notification_badge,
            Self::ShellMarks => &mut p.shell_marks,
            Self::CheckUpdates => &mut p.check_updates,
            Self::Scrollbars => &mut p.vertical_scrollbars,
            Self::Width => &mut p.full_width,
            Self::ChatDisabled => &mut p.chat_disabled,
            Self::ChatHideStatus => &mut p.chat_hide_status,
            Self::ChatButtons => &mut p.chat_buttons,
            Self::ChatOneSide => &mut p.chat_one_side,
            Self::ChatWideBubbles => &mut p.chat_wide_bubbles,
            Self::Wrap => &mut p.editor_wrap,
            _ => return None,
        })
    }

    fn level(self, p: &mut Preferences) -> Option<(&mut u8, RangeInclusive<u8>, u8)> {
        let value = match self {
            Self::Opacity => &mut p.background_opacity,
            Self::PluginStripHeight => &mut p.plugin_strip_height,
            Self::WheelLines => &mut p.wheel_lines,
            Self::TerminalSize => &mut p.font_size,
            Self::InterfaceSize => &mut p.ui_size,
            Self::PaneSize => &mut p.pane_size,
            Self::ChatSize => &mut p.chat_size,
            Self::InputSize => &mut p.composer_size,
            Self::EditorSize => &mut p.editor_size,
            Self::BarSize => &mut p.bar_size,
            Self::StatusSize => &mut p.status_size,
            _ => return None,
        };
        let spec = self.spec();
        let [min, max] = spec.range.unwrap();
        Some((value, min..=max, spec.step.unwrap()))
    }
}

impl Menu {
    fn control(self) -> Control {
        match self {
            Self::Theme(l) => l.control(),
            Self::Icons => Control::FileIcons,
            Self::Closing(c) | Self::Rule(c) => c,
            Self::Cursor => Control::CursorShape,
            Self::Sound => Control::NotificationSound,
            Self::Color => Control::Target,
        }
    }
    fn len(self, p: &Editor) -> usize {
        match self {
            Self::Theme(l) => p.library.list(l).count() + usize::from(l == Layer::Editor),
            Self::Icons => p.icon_library.list().count(),
            Self::Closing(_) => ClosePolicy::ALL.len(),
            Self::Rule(_) => Rule::ALL.len(),
            Self::Cursor => CursorShape::ALL.len(),
            Self::Sound => sound::names().count() + 1,
            Self::Color => p.layer.len(),
        }
    }
    fn current(self, p: &Editor) -> Option<usize> {
        match self {
            Self::Theme(l) => {
                let id = p.options.id(l);
                if id == FOLLOW {
                    return Some(0);
                }
                p.library
                    .list(l)
                    .position(|(key, _)| key == id)
                    .map(|i| i + usize::from(l == Layer::Editor))
            }
            Self::Icons => {
                let id = &p.options.file_icons;
                p.icon_library.list().position(|(key, _)| key == *id)
            }
            Self::Closing(Control::CloseTab) => Some(p.options.close_tab as usize),
            Self::Closing(_) => Some(p.options.close_window as usize),
            Self::Rule(c) => p.options.rule(c).map(|rule| rule as usize),
            Self::Cursor => Some(p.options.cursor_shape as usize),
            // The last item stands for all files.
            Self::Sound => {
                let mut names = sound::names();
                let at = names.position(|name| name == p.options.notification_sound);
                at.or(Some(self.len(p) - 1))
            }
            Self::Color => Some(p.selected),
        }
    }
}
pub(super) struct Editor {
    /// What to know before a restart of the service.
    pub(super) service_note: Option<&'static str>,
    // The keyboard position. A pointer press clears it until the next Tab.
    // On a text field that field has focus, otherwise the panel does.
    cursor: Option<Control>,
    /// The saved permission that the keyboard would remove.
    permission: usize,
    preview: Preview,
    menu: Option<(Menu, usize)>,
    spectrum: Option<colors::Spectrum>,
    picker: fonts::Picker,
    languages: Option<language::Picker>,
    agents: Option<agents::Form>,
    /// The tab of the page Agents, and which of them are installed.
    pub(super) kind: crate::agents::Kind,
    installed: agents::Installed,
    pub(super) source: Option<source::Source>,
    /// What was saved when Settings opened, without the edits.
    opened: Preferences,
    /// Why the file could not be read then. The values in use stand in for it.
    unreadable: Option<String>,
    // Reload also changes the global preferences. These were not local choices.
    reloaded: std::collections::HashSet<String>,
    menu_scroll: gpui::ScrollHandle,
    face: Option<Face>,
    options: Preferences,
    font: [Entity<Draft>; 3],
    hex: Entity<Draft>,
    selected: usize,
    layer: Layer,
    library: Library,
    icon_library: IconLibrary,
    // The theme in the draft, for the samples.
    icons: Icons,
    dialog: Option<themes::Dialog>,
    families: Vec<String>,
    scroll: gpui::ScrollHandle,
    _inputs: Vec<Subscription>,
    error: Option<String>,
    /// The sound to hear in Settings.
    playing: Option<Task<()>>,
}

fn field(label: &str, text: String, cx: &mut Context<SettingsWindow>) -> Entity<Draft> {
    cx.new(|cx| {
        let mut f = Draft::field(label, "", cx);
        f.set_text(text, cx);
        f
    })
}

/// The second and third font can be empty.
fn check_family(
    face: Face,
    slot: usize,
    family: &str,
    families: &[String],
    text: &TextSystem,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        (slot > 0 && family.is_empty()) || families.iter().any(|name| name == family),
        tr("Font not found. Type part of a name and choose an installed font.")
    );
    if slot == 0 && face == Face::Terminal {
        let id = text.resolve_font(&gpui::font(family.to_owned()));
        let width = |c| text.advance(id, px(16.), c).ok().map(|size| size.width);
        anyhow::ensure!(
            width('i').is_some() && width('i') == width('W'),
            tr("Choose a fixed-width font for the terminal grid.")
        );
    }
    Ok(())
}

// Close choices, line wrapping, permissions and the look of Files can be
// remembered while Settings is open.
// Any other change on disk belongs to someone else and must not be overwritten.
fn merge_saved(
    options: &Preferences,
    opened: &Preferences,
    disk: &Preferences,
    current: &Preferences,
    conflicts: &std::collections::HashSet<String>,
) -> Option<Preferences> {
    let mut merged = options.clone();
    let mut expected = opened.clone();
    macro_rules! remembered {
        ($($field:ident)+) => {$(
            if options.$field == opened.$field {
                merged.$field = disk.$field.clone();
                expected.$field = disk.$field.clone();
            } else if disk.$field == options.$field
                || disk.$field == current.$field && !conflicts.contains(stringify!($field)) {
                expected.$field = disk.$field.clone();
            }
        )+};
    }
    remembered!(editor_wrap close_tab close_window agent_permissions enabled_plugins plugin_parts files);
    // It can hold a newer rule for agents, so changes on both sides conflict.
    if options.kept == opened.kept {
        merged.kept = disk.kept.clone();
        expected.kept = disk.kept.clone();
    }
    // A save can fail after writing these options. Allow another attempt.
    let mut written = options.clone();
    written.paint = disk.paint;
    (expected == *disk || written == *disk).then_some(merged)
}

impl Preferences {
    fn rule_mut(&mut self, control: Control) -> Option<&mut Rule> {
        Some(match control {
            Control::AgentLayout => &mut self.agent_layout,
            Control::AgentRead => &mut self.agent_read,
            Control::AgentInput => &mut self.agent_input,
            Control::AgentManage => &mut self.agent_manage,
            _ => return None,
        })
    }

    fn rule(&self, control: Control) -> Option<Rule> {
        self.clone().rule_mut(control).copied()
    }
}

impl Editor {
    fn merge_disk(&mut self, current: &Preferences) -> anyhow::Result<()> {
        if let Some(e) = &self.unreadable {
            anyhow::bail!(e.clone());
        }
        let disk = source::on_disk().map_err(|e| anyhow::Error::msg(source::unreadable(&e)))?;
        self.options = merge_saved(&self.options, &self.opened, &disk, current, &self.reloaded)
            .ok_or_else(|| anyhow::Error::msg(source::changed("settings.json")))?;
        Ok(())
    }

    /// Follow a change of the plugins that was saved without this window. Other
    /// edits stay. The text of a JSON draft still has the old values, so Save
    /// refuses the draft if it also changes them.
    pub(super) fn follow(&mut self, edit: &impl Fn(&mut Preferences)) {
        if self.source.as_ref().is_some_and(|source| source.draft) {
            let changed = ["enabled_plugins", "plugin_parts", "agent_permissions"];
            self.reloaded.extend(changed.map(str::to_owned));
            return;
        }
        edit(&mut self.options);
        edit(&mut self.opened);
    }

    // A load error stays visible until Settings reopens.
    fn failure(&self) -> Option<&String> {
        self.error.as_ref().or(self.unreadable.as_ref())
    }

    pub(super) fn font_match(&self, q: &str) -> bool {
        self.families
            .iter()
            .any(|name| name.to_lowercase().contains(q))
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.source
            .as_ref()
            .is_some_and(|s| s.field.read(cx).composing())
            || self
                .agents
                .as_ref()
                .is_some_and(|a| a.fields.iter().any(|f| f.read(cx).composing()))
            || self.font.iter().any(|field| field.read(cx).composing())
            || self.hex.read(cx).composing()
            || self
                .languages
                .as_ref()
                .is_some_and(|p| p.input.read(cx).composing())
    }

    fn reset_page(&mut self, page: Page) {
        let defaults = serde_json::to_value(Preferences::default()).unwrap();
        let mut current = serde_json::to_value(&self.options).unwrap();
        for (id, _) in Section::of(page).fields() {
            for key in id.spec().value.split_whitespace() {
                current[key] = defaults[key].clone();
                self.options.choose(key, false);
            }
        }
        let paint = self.options.paint;
        let kept = std::mem::take(&mut self.options.kept);
        self.options = serde_json::from_value(current).unwrap();
        self.options.kept = kept;
        if page != Page::Appearance {
            self.options.paint = paint;
        }
        let id = self.options.file_icons.clone();
        self.select_icons(id);
    }

    fn color(&mut self) -> &mut Color {
        let k = usize::from(self.options.is_light());
        self.layer.slot(&mut self.options.paint[k], self.selected).1
    }

    fn sync(&mut self, cx: &App) -> anyhow::Result<()> {
        *self.color() = Color::try_from(self.hex.read(cx).text().trim().to_owned())
            .map_err(anyhow::Error::msg)?;
        let face = self.face.unwrap_or(Face::Terminal);
        for (i, current) in face.fields(&mut self.options).into_iter().enumerate() {
            let family = self.font[i].read(cx).text().trim();
            if family != current.as_str() {
                check_family(face, i, family, &self.families, cx.text_system())?;
                *current = family.to_owned().into();
            }
        }
        self.options.validate()
    }

    fn field(&self, control: Control) -> &Entity<Draft> {
        if control == Control::Hex {
            &self.hex
        } else {
            &self.font[control.font_slot().unwrap()]
        }
    }

    fn close_lists(&mut self) {
        self.menu = None;
        self.spectrum = None;
        self.languages = None;
        self.picker.close();
    }

    fn focus_field(&mut self, control: Control, w: &mut Window, cx: &mut Context<SettingsWindow>) {
        self.cursor = Some(control);
        let field = self.field(control);
        w.focus(&field.read(cx).focus.clone(), cx);
        field.update(cx, |f, cx| f.edit(TextEdit::SelectAll, w, cx));
    }

    fn next_control(&self, page: Page, back: bool) -> (Control, usize) {
        let field = match page {
            Page::Fonts => Control::Font,
            Page::Appearance => Control::Hex,
            _ => Control::Language,
        };
        let mut order = Section::of(page).tab_order();
        order.retain(|(id, _)| match id {
            Control::AgentPermissions => !self.options.agent_permissions.is_empty(),
            Control::ScreenshotReset => !self.options.screenshot_folder.is_empty(),
            Control::PlaySound => self.options.notification_sound != sound::OFF,
            _ => id.visible(self.face),
        });
        let at = |control: Control| order.iter().position(|&(c, _)| c == control);
        let n = order.len();
        order[match self.cursor.and_then(at) {
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
            None => at(field).unwrap_or(0),
        }]
    }

    fn choice(&self, control: Control) -> Option<(usize, usize)> {
        let p = &self.options;
        if let Some(on) = control.flag(&mut p.clone()) {
            return Some(((*on).into(), 2));
        }
        Some(match control {
            Control::Language => (
                Language::ALL.iter().position(|&l| l == p.language).unwrap(),
                Language::ALL.len(),
            ),
            Control::Mode => ((!p.is_light()).into(), 2),
            Control::Face => (
                Face::ALL.iter().position(|&face| Some(face) == self.face)?,
                Face::ALL.len(),
            ),
            Control::MinimumContrast => (p.minimum_contrast as usize, MinimumContrast::ALL.len()),
            Control::TerminalEngine => (p.terminal_engine as usize, TerminalEngine::ALL.len()),
            Control::Cjk => (p.cjk as usize, Cjk::ALL.len()),
            _ => return None,
        })
    }

    /// Any choice counts, also the value that was already shown.
    fn chosen(&mut self, control: Control) {
        // This one only selects the text whose font to edit.
        if control != Control::Face
            && let Some(field) = catalog::CATALOG.fields.get(&control)
        {
            for key in field.value.split_whitespace() {
                self.options.choose(key, false);
            }
        }
    }

    fn pick(
        &mut self,
        control: Control,
        i: usize,
        w: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) {
        self.chosen(control);
        if let Some(on) = control.flag(&mut self.options) {
            *on = i == 1;
            return;
        }
        match control {
            Control::Language => self.options.language = Language::ALL[i],
            Control::Mode => {
                self.change_mode([Appearance::Light, Appearance::Dark][i], cx);
            }
            Control::Face => self.select_face(Some(Face::ALL[i]), w, cx),
            Control::MinimumContrast => self.options.minimum_contrast = MinimumContrast::ALL[i],
            Control::TerminalEngine => self.options.terminal_engine = TerminalEngine::ALL[i],
            Control::Cjk => self.options.cjk = Cjk::ALL[i],
            _ => {}
        }
    }

    fn adjust(&mut self, control: Control, up: bool) {
        self.chosen(control);
        if let Some((value, range, step)) = control.level(&mut self.options) {
            *value = if up {
                value.saturating_add(step).min(*range.end())
            } else {
                value.saturating_sub(step).max(*range.start())
            };
        }
    }

    fn select_face(
        &mut self,
        face: Option<Face>,
        w: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) {
        self.picker.close();
        self.spectrum = None;
        self.face = face;
        self.preview = match face {
            Some(Face::Editor | Face::Pane) => Preview::Editor,
            Some(Face::Chat | Face::Input | Face::Status) => Preview::Chat,
            _ => Preview::Terminal,
        };
        self.menu = None;
        self.cursor = None;
        for (i, name) in face
            .unwrap_or(Face::Terminal)
            .fields(&mut self.options)
            .into_iter()
            .enumerate()
        {
            self.font[i].update(cx, |f, cx| f.set_text(name.to_string(), cx));
        }
        self.scroll.scroll_to_item(0);
        if face.is_some() {
            self.focus_field(Control::Font, w, cx);
        }
    }

    fn change_mode(&mut self, mode: Appearance, cx: &mut Context<SettingsWindow>) {
        self.options.appearance = mode;
        self.refresh_hex(cx);
    }

    fn refresh_hex(&mut self, cx: &mut Context<SettingsWindow>) {
        self.spectrum = None;
        self.menu = None;
        let text = (*self.color()).into();
        self.hex.update(cx, |f, cx| f.set_text(text, cx));
    }

    fn choose(&mut self, slot: usize, w: &mut Window, cx: &mut Context<SettingsWindow>) {
        self.selected = slot;
        self.scroll.scroll_to_item(0);
        self.refresh_hex(cx);
        self.focus_field(Control::Hex, w, cx);
    }
}

impl super::Tabs {
    pub(super) fn apply_preferences(
        &mut self,
        options: Preferences,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = cx.global::<Preferences>().clone();
        let resize = old.font_size != options.font_size || old.font_family != options.font_family;
        let resize_bar = old.bar_size != options.bar_size;
        let language = old.language != options.language;
        let reflow = resize
            || old.cjk != options.cjk
            || old.ui_family != options.ui_family
            || old.ui_fallbacks != options.ui_fallbacks
            || old.ui_ligatures != options.ui_ligatures
            || old.ui_size != options.ui_size
            || language
            || old.auto_spacing != options.auto_spacing
            || old.normalize_spaces != options.normalize_spaces
            || old.chat_ligatures != options.chat_ligatures
            || old.font_ligatures != options.font_ligatures
            || old.chat_family != options.chat_family
            || old.chat_fallbacks != options.chat_fallbacks
            || old.font_fallbacks != options.font_fallbacks
            || old.chat_size != options.chat_size
            || old.full_width != options.full_width
            || old.chat_one_side != options.chat_one_side
            || old.chat_wide_bubbles != options.chat_wide_bubbles;
        let icons = old.file_icons != options.file_icons;
        let theme = old.paint != options.paint
            || old.appearance != options.appearance
            || Layer::ALL.into_iter().any(|l| old.id(l) != options.id(l));
        let background = (old.window_background() != options.window_background())
            .then(|| options.window_background());
        set_language(options.language);
        // Search and other small windows show the colors, fonts and texts, too.
        // This happens once for each save, never while a value is dragged.
        cx.refresh_windows();
        #[cfg(target_os = "macos")]
        if language {
            crate::platform::menu::translate(cx);
        }
        crate::wire::set_colors(&options.terminal());
        crate::wire::set_engine(options.terminal_engine);
        if old.notification_sound != options.notification_sound {
            sound::keep(&options.notification_sound, None, cx);
        }
        let plugins = old.enabled_plugins != options.enabled_plugins;
        cx.set_global(options);
        if plugins {
            crate::packages::sync(cx);
        }
        if icons {
            Icons::install(cx);
        }
        let refresh = |tabs: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            if let Some(style) = background {
                w.set_background_appearance(style);
            }
            tabs.load_window_events("window-config-reloaded", w, cx);
            if theme {
                tabs.changed("theme.changed", || {
                    let p = cx.global::<Preferences>();
                    serde_json::json!({
                        "mode": p.appearance,
                        "interface": p.id(Layer::Ui),
                        "terminal": p.id(Layer::Terminal),
                        "editor": p.id(Layer::Editor),
                    })
                });
            }
            if icons {
                tabs.changed(
                    "icons.changed",
                    || serde_json::json!({ "theme": cx.global::<Preferences>().file_icons }),
                );
            }
            tabs.changed("settings.changed", || {
                let settings = outside::changed(&old, cx.global::<Preferences>());
                serde_json::json!({ "settings": settings })
            });
            let metrics = Metrics::configured(cx, None);
            for (_, client) in &tabs.pages {
                client.update(cx, |page, cx| {
                    if resize {
                        page.grid.metrics = metrics;
                    }
                    if resize || resize_bar {
                        page.resize(w, cx);
                    }
                    if reflow {
                        page.conversation.remeasure();
                    }
                    page.leave_chat(w, cx);
                    // A tab that started in the terminal stays there.
                    if old.chat_disabled
                        && let Some(chat) = &mut page.chat
                    {
                        chat.open_when_ready = false;
                    }
                    page.view.tell_colors();
                    page.conversation.editor.update(cx, |_, cx| cx.notify());
                    // The worker translated the titles of the rows. Read them
                    // again as F5 does, but never drop an answer on its way or
                    // take the keyboard from another view.
                    if language
                        && (!page.can_focus_input(w, cx) || page.focus.contains_focused(w, cx))
                        && matches!(
                            page.mode,
                            crate::Mode::Chat(crate::Projection::Events { checking: None, .. })
                        )
                    {
                        page.enable(w, cx);
                    }
                    cx.notify();
                });
            }
            if language {
                tabs.sessions.translate(cx);
            }
            tabs.refresh_layout(w, cx);
            if tabs.panel.is_none() {
                tabs.title(w, cx);
            }
            cx.notify();
        };
        for other in cx
            .windows()
            .iter()
            .filter(|h| h.window_id() != w.window_handle().window_id())
            .filter_map(|h| h.downcast::<Self>())
        {
            let _ = other.update(cx, refresh);
        }
        refresh(self, w, cx);
    }
}

impl SettingsWindow {
    pub(super) fn preferences(cx: &mut Context<Self>) -> Editor {
        // Read first. A change while loading must not look like the opened file.
        let opened = source::on_disk();
        let (mut options, opened, unreadable) =
            match Preferences::load().and_then(|p| Ok((p, opened?))) {
                Ok((options, opened)) => (options, opened, None),
                Err(e) => {
                    let used = cx.global::<Preferences>().clone();
                    (used.clone(), used, Some(source::unreadable(&e)))
                }
            };
        let (library, icon_library, error) =
            match Library::load().and_then(|lib| Ok((lib, IconLibrary::load()?))) {
                Ok((lib, icons)) => (lib, icons, None),
                Err(e) => (
                    Library::default(),
                    IconLibrary::default(),
                    Some(e.to_string()),
                ),
            };
        let id = &options.file_icons;
        let icons = icon_library.get(id);
        let icons = icons.map_or_else(|_| Icons::fallback(id), |set| Icons::new(id, set));
        let labels = &Control::Font.spec().parts;
        let names = Face::Terminal
            .fields(&mut options)
            .map(|name| name.to_string());
        let font = std::array::from_fn(|i| {
            let placeholder = if i == 0 { "" } else { tr("Auto") };
            let name = names[i].clone();
            cx.new(|cx| {
                let mut field = Draft::field(tr(&labels[i]), placeholder, cx);
                field.set_text(name, cx);
                field
            })
        });
        let hex = field(tr("Hex"), options.colors().accent.into(), cx);
        let inputs = font
            .iter()
            .chain([&hex])
            .enumerate()
            .map(|(i, field)| {
                cx.observe(field, move |tabs, _, cx| {
                    let p = &mut tabs.editor;
                    if i < p.font.len() {
                        p.font_edited(i, cx);
                    }
                    p.error = p.sync(cx).err().map(|e| e.to_string());
                    cx.notify();
                })
            })
            .collect();
        Editor {
            service_note: None,
            cursor: None,
            permission: 0,
            face: None,
            spectrum: None,
            picker: fonts::Picker::default(),
            languages: None,
            agents: None,
            kind: Default::default(),
            installed: Default::default(),
            source: None,
            opened,
            unreadable,
            reloaded: Default::default(),
            menu: None,
            preview: Preview::Terminal,
            menu_scroll: gpui::ScrollHandle::new(),
            options,
            font,
            hex,
            selected: 0,
            layer: Layer::Ui,
            library,
            icon_library,
            icons,
            dialog: None,
            families: Vec::new(),
            scroll: gpui::ScrollHandle::new(),
            _inputs: inputs,
            error,
            playing: None,
        }
    }

    pub(super) fn load_font_names(&mut self, cx: &mut Context<Self>) {
        fonts::load(cx);
        if self.editor.families.is_empty() {
            self.editor.families = cx.text_system().all_font_names();
        }
    }

    pub(super) fn prepare_editor(
        &mut self,
        page: Page,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if page == Page::Fonts {
            self.load_font_names(cx);
        }
        let p = &mut self.editor;
        if matches!(
            page,
            Page::Appearance
                | Page::Language
                | Page::Terminal
                | Page::Chat
                | Page::Permissions
                | Page::Tools
                | Page::Fonts
                | Page::About
        ) && p.face.is_some() != (page == Page::Fonts)
        {
            if let Err(e) = p.sync(cx) {
                p.error = Some(e.to_string());
                cx.notify();
                return false;
            }
            p.select_face((page == Page::Fonts).then_some(Face::Terminal), w, cx);
        }
        p.close_lists();
        p.cursor = None;
        match page {
            Page::Language => p.cursor = Some(Control::Language),
            Page::Chat => p.preview = Preview::Chat,
            Page::Fonts => p.focus_field(Control::Font, w, cx),
            Page::Acp => {
                if p.agents.is_some() {
                    self.focus_agent_field(0, w, cx);
                } else {
                    self.agent_form(None, w, cx);
                }
                self.look_for_agents(cx);
            }
            _ => {}
        }
        true
    }

    fn edit_preferences(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Editor, &mut Window, &mut Context<Self>),
    ) {
        let p = &mut self.editor;
        if !p.composing(cx) {
            f(p, w, cx);
            cx.notify();
        }
    }

    /// Whether nothing is edited that has a Save of its own: an agent, a host or
    /// the JSON of a separate file. If something is, this shows it with the reason.
    fn others_settled(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.editor.error = None;
        let source = self.editor.source.as_ref();
        let source = source.is_some_and(|s| !s.draft) && !self.leave_source(true, w, cx);
        let form = self.editor.agents.as_ref();
        let page = if form.is_some_and(|form| form.edited(cx)) {
            Page::Acp
        } else if self.hosts.unsaved(cx) {
            Page::Hosts
        } else if source {
            self.page
        } else {
            return true;
        };
        let elsewhere = |s: &Self, cx: &App| s.page != page || s.filtering(cx);
        if !source && elsewhere(self, cx) {
            self.select(page, w, cx);
        }
        // A dialog or an input method can keep the user on another page.
        let elsewhere = elsewhere(self, cx);
        let reason = Some(tr("Save or discard your edits first.").to_owned());
        if self.refused_by_dialog(cx) {
            // It shows the reason.
        } else if !source && self.page == Page::Hosts && !self.filtering(cx) {
            self.hosts.error = reason;
        } else if source || elsewhere {
            // Invalid JSON in the way has already given its own reason.
            self.editor.error = self.editor.error.take().or(reason);
        } else if let Some(form) = &mut self.editor.agents {
            form.can_leave(cx);
        }
        cx.notify();
        false
    }

    /// An open dialog has the window. Show there why it cannot close.
    fn refused_by_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        let reason = Some(tr("Save or discard your edits first.").to_owned());
        if let Some(dialog) = &self.dialog {
            dialog.update(cx, |dialog, cx| {
                dialog.error = reason;
                cx.notify();
            });
        } else if let Some(dialog) = &mut self.editor.dialog {
            dialog.error = reason;
            cx.notify();
        } else {
            return false;
        }
        true
    }

    /// Returns `next` if nothing would be lost now. If the form has changes, this
    /// asks instead and runs `next` after **Save** or **Discard**.
    pub(super) fn answered<F: FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static>(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        next: F,
    ) -> Option<F> {
        if !self.others_settled(w, cx) {
            return None;
        }
        if !self.editor.edited(cx) {
            return Some(next);
        }
        if self.refused_by_dialog(cx) {
            return None;
        }
        self.editor.close_lists();
        cx.notify();
        let discard = Rc::new(Cell::new(false));
        let next = Cell::new(Some(next));
        let parent = cx.weak_entity();
        let path = Preferences::path().map(|path| crate::views::display_path(&path));
        Dialog::open(
            msg("Save changes to {}?", &[&"settings.json"]),
            path.unwrap_or_default(),
            Prompt::Save(discard.clone()),
            w,
            cx,
            move |_, _, w, cx| {
                parent.update(cx, |s, cx| {
                    if !discard.take() {
                        s.save_preferences(cx)?;
                    }
                    if let Some(next) = next.take() {
                        next(s, w, cx);
                    }
                    anyhow::Ok(Outcome::Done)
                })?
            },
        );
        None
    }

    /// Write the form and apply it. The form also shows the error.
    fn save_preferences(&mut self, cx: &mut Context<Self>) -> anyhow::Result<()> {
        let p = &mut self.editor;
        p.picker.close();
        let written = p.read_edits(cx).and_then(|_| {
            let turn = Preferences::turn(&Preferences::path()?)?;
            p.merge_disk(cx.global::<Preferences>())?;
            p.library.stage(&mut p.options);
            saved::store(&p.options, &mut p.library, &mut p.icon_library, &turn)
        });
        if let Err(e) = written {
            p.error = Some(e.to_string());
            cx.notify();
            return Err(e);
        }
        p.opened = p.options.clone();
        let _ = self.main.update(cx, |tabs, w, cx| {
            tabs.apply_preferences(p.options.clone(), w, cx);
        });
        Ok(())
    }

    /// The buttons below the form. **Cancel** beside **Save** is an answer, so it
    /// drops the changes without another question.
    pub(super) fn finish_preferences(
        &mut self,
        save: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editor.composing(cx)
            && self.others_settled(w, cx)
            && (!save || self.save_preferences(cx).is_ok())
        {
            child_window::close(self.main, w, cx);
        }
    }

    fn pick_preference(
        &mut self,
        control: Control,
        i: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_preferences(w, cx, |p, w, cx| p.pick(control, i, w, cx));
    }

    pub(super) fn focus_preference(
        &mut self,
        (control, section): (Control, usize),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = &mut self.editor;
        p.picker.close();
        if let Some(role) = control.font_role()
            && p.face != Some(role)
        {
            p.select_face(Some(role), w, cx);
        }
        p.scroll.scroll_to_item(section);
        if control.text_input() {
            p.focus_field(control, w, cx);
        } else {
            p.cursor = Some(control);
            w.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Pick a folder or a file for a setting.
    fn choose_path(
        folder: bool,
        apply: fn(&mut Editor, String, &mut Context<Self>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prompt = if folder {
            "Choose folder…"
        } else {
            "Custom file…"
        };
        let picker = cx.prompt_for_paths(gpui::PathPromptOptions {
            directories: folder,
            files: !folder,
            multiple: false,
            prompt: Some(tr(prompt).into()),
        });
        cx.spawn_in(w, async move |this, cx| {
            let picked = async {
                let Some(path) = picker.await??.and_then(|mut paths| paths.pop()) else {
                    return Ok(None);
                };
                path.into_os_string()
                    .into_string()
                    .map(Some)
                    .map_err(|_| anyhow::anyhow!(tr("Use a UTF-8 path.")))
            }
            .await;
            let _ = this.update(cx, |settings, cx| {
                let p = &mut settings.editor;
                match picked {
                    Ok(Some(path)) => {
                        p.error = None;
                        apply(p, path, cx);
                    }
                    Ok(None) => return,
                    Err(e) => p.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn activate_preference(&mut self, control: Control, w: &mut Window, cx: &mut Context<Self>) {
        match control {
            Control::ResetLayout => {
                self.ask_reset_layout(self.editor.options.default_sidebar, w, cx)
            }
            Control::ScreenshotFolder => Self::choose_path(
                true,
                |p, path, _| {
                    p.options.screenshot_folder = path;
                    p.chosen(Control::ScreenshotFolder);
                },
                w,
                cx,
            ),
            Control::NotificationSound => self.open_dropdown(Menu::Sound, w, cx),
            Control::PlaySound => self.editor.play_sound(cx),
            Control::ScreenshotReset => {
                self.editor.options.screenshot_folder.clear();
                self.editor.chosen(Control::ScreenshotFolder);
                cx.notify();
            }
            Control::AgentPermissions => self.editor.remove_permission(self.editor.permission),
            Control::CheckNow if !cx.global::<Updates>().checking() => {
                crate::update::check(cx).detach()
            }
            Control::RestartWindow => self.restart(false, cx),
            Control::RestartService => self.restart(true, cx),
            Control::Cancel => self.finish_preferences(false, w, cx),
            Control::Save => self.finish_preferences(true, w, cx),
            Control::CloseTab | Control::CloseWindow => {
                self.open_dropdown(Menu::Closing(control), w, cx)
            }
            Control::AgentLayout
            | Control::AgentRead
            | Control::AgentInput
            | Control::AgentManage => self.open_dropdown(Menu::Rule(control), w, cx),
            Control::CursorShape => self.open_dropdown(Menu::Cursor, w, cx),
            Control::Language => self.open_languages(w, cx),
            Control::EditorTheme => self.open_dropdown(Menu::Theme(Layer::Editor), w, cx),
            Control::TerminalTheme => self.open_dropdown(Menu::Theme(Layer::Terminal), w, cx),
            Control::ThemeActions => self.show_themes(Some(self.editor.layer), w, cx),
            Control::FileIcons => self.open_dropdown(Menu::Icons, w, cx),
            Control::IconActions => self.show_themes(None, w, cx),
            Control::Scheme => self.open_dropdown(Menu::Theme(Layer::Ui), w, cx),
            Control::Target => self.open_dropdown(Menu::Color, w, cx),
            Control::Spectrum => self.open_spectrum(w, cx),
            Control::FontList | Control::SecondList | Control::ThirdList => {
                let slot = Control::LISTS.iter().position(|&id| id == control).unwrap();
                self.edit_preferences(w, cx, |p, w, cx| p.toggle_fonts(slot, w, cx))
            }
            Control::Reset if !self.filtering(cx) => {
                let page = self.page;
                let focus = self.focus.clone();
                self.edit_preferences(w, cx, |p, w, cx| {
                    p.reset_page(page);
                    p.error = None;
                    match page {
                        Page::Language
                        | Page::Terminal
                        | Page::Chat
                        | Page::Permissions
                        | Page::Tools
                        | Page::About => {
                            p.cursor = Section::of(page).tab_order().first().map(|&(id, _)| id);
                            w.focus(&focus, cx);
                        }
                        Page::Appearance => {
                            p.preview = Preview::Terminal;
                            p.layer = Layer::Ui;
                            p.selected = 0;
                            p.refresh_hex(cx);
                            p.focus_field(Control::Hex, w, cx);
                        }
                        Page::Fonts => p.select_face(p.face, w, cx),
                        _ => unreachable!(),
                    }
                })
            }
            _ => {}
        }
    }

    // Return true when the focused control uses the key. Text fields keep theirs.
    fn control_key(
        &mut self,
        control: Control,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let p = &mut self.editor;
        let press = matches!(key, "enter" | "space");
        let arrow = matches!(key, "left" | "right" | "up" | "down");
        if control == Control::Language && (press || matches!(key, "up" | "down")) {
            self.open_languages(w, cx);
        } else if let Some((at, count)) = p.choice(control) {
            let next = match key {
                "right" | "down" => (at + 1).min(count - 1),
                "left" | "up" => at.saturating_sub(1),
                _ if press => (at + 1) % count,
                _ => return false,
            };
            p.pick(control, next, w, cx);
            // A choice can move focus to a field. Stay in the group.
            p.cursor = Some(control);
            w.focus(&self.focus, cx);
        } else if control == Control::AgentPermissions && arrow {
            let last = p.options.agent_permissions.len().saturating_sub(1);
            p.permission = match key {
                "up" | "left" => p.permission.saturating_sub(1),
                _ => (p.permission + 1).min(last),
            };
        } else if control.level(&mut p.options).is_some() {
            if !arrow {
                return false;
            }
            p.adjust(control, matches!(key, "right" | "up"));
        } else if press {
            self.activate_preference(control, w, cx);
        } else {
            return false;
        }
        cx.notify();
        true
    }

    fn open_dropdown(&mut self, menu: Menu, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        self.edit_preferences(w, cx, |p, _, cx| {
            p.spectrum = None;
            p.cursor = Some(menu.control());
            if let Menu::Theme(l) = menu {
                p.edit_layer(l, cx);
            }
            let i = menu.current(p).unwrap_or(0);
            if matches!(menu, Menu::Color | Menu::Theme(_)) {
                p.scroll.scroll_to_item(0);
            }
            p.menu = Some((menu, i));
            p.menu_scroll = gpui::ScrollHandle::new();
            p.menu_scroll.scroll_to_item(i);
        });
    }

    pub(super) fn preference_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let agents = self.page == Page::Acp && !self.filtering(cx);
        let p = &mut self.editor;
        if !w.is_window_active()
            || crate::platform::input::types_character(e, cx)
            || p.composing(cx)
        {
            return;
        }
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if agents {
            if !self.stop_key(e, w, cx) && self.agent_key(key, mods, w, cx) {
                cx.stop_propagation();
            }
            return;
        }
        // A press can move focus to a field or open a menu. Its repeats must not
        // pick from the menu or save.
        let typing =
            p.languages.is_some() || p.cursor.is_some_and(Control::text_input) && p.menu.is_none();
        if e.is_held && (key == "enter" || key == "space" && !typing) {
            cx.stop_propagation();
            return;
        }
        if p.languages.is_some() {
            if self.language_key(key, mods, w, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if p.font_key(key, mods, w, cx) || p.spectrum_key(key, mods, cx) {
            cx.stop_propagation();
            return;
        }
        let control = p
            .cursor
            .filter(|c| !c.text_input())
            .filter(|_| p.menu.is_none() && mods == Modifiers::default());
        if let Some(control) = control
            && self.control_key(control, key, w, cx)
        {
            cx.stop_propagation();
            return;
        }
        let p = &mut self.editor;
        if let Some((menu, at)) = p.menu {
            let last = menu.len(p) - 1;
            self.edit_preferences(w, cx, |p, w, cx| {
                let next = match key {
                    "escape" | "tab" => {
                        p.menu = None;
                        return;
                    }
                    "enter" | "space" => return p.apply_item(menu, at, w, cx),
                    "up" => at.saturating_sub(1),
                    "down" => (at + 1).min(last),
                    "home" => 0,
                    "end" => last,
                    _ => return,
                };
                p.menu = Some((menu, next));
                p.menu_scroll.scroll_to_item(next);
            });
        } else if matches!(self.page, Page::Appearance | Page::Fonts)
            && let Some([n @ b'1'..=b'8']) = alt_key(e).map(str::as_bytes)
        {
            let index = usize::from(n - b'1');
            if p.face.is_some() {
                self.edit_preferences(w, cx, |p, w, cx| {
                    p.select_face(Some(Face::ALL[index]), w, cx)
                });
            } else if index == 7 {
                let layer = p.layer;
                self.show_themes(Some(layer), w, cx);
            } else if index == 6 {
                self.open_dropdown(Menu::Theme(Layer::Terminal), w, cx);
            } else if index == 5 {
                self.open_dropdown(Menu::Theme(Layer::Editor), w, cx);
            } else if index == 4 {
                p.options.background_blur = !p.options.background_blur;
                p.chosen(Control::Blur);
                cx.notify();
            } else if index == 3 {
                let mode = match p.options.appearance {
                    Appearance::Light => Appearance::Dark,
                    Appearance::Dark => Appearance::Light,
                };
                p.change_mode(mode, cx);
                cx.notify();
            } else if index == 2 {
                self.open_spectrum(w, cx);
            } else if let Some(&menu) = [Menu::Theme(Layer::Ui), Menu::Color].get(index) {
                self.open_dropdown(menu, w, cx);
            }
        } else if key == "s" && mods == Modifiers::secondary_key(cx) {
            self.finish_preferences(true, w, cx);
        } else if key == "tab" && (mods == Modifiers::default() || mods == Modifiers::shift()) {
            let next = p.next_control(self.page, mods.shift);
            self.focus_preference(next, w, cx);
        } else if mods == Modifiers::default() {
            match key {
                "escape" => self.close(w, cx),
                "enter" => self.finish_preferences(true, w, cx),
                "pageup" | "pagedown" => {
                    let scroll = &p.scroll;
                    let mut offset = scroll.offset();
                    let page = scroll.bounds().size.height;
                    offset.y += if key == "pageup" { page } else { -page };
                    offset.y = offset.y.clamp(-scroll.max_offset().y, px(0.));
                    scroll.set_offset(offset);
                    cx.notify();
                }
                _ => return,
            }
        } else {
            return;
        }
        cx.stop_propagation();
    }
}

pub(super) fn button(cx: &App, ui: UiColors, label: &'static str) -> Stateful<Div> {
    button_with_id(cx, ui, label, label, false)
}

pub(super) fn primary_button(cx: &App, ui: UiColors, label: &'static str) -> Stateful<Div> {
    button_with_id(cx, ui, label, label, true)
}

fn button_with_id(
    cx: &App,
    ui: UiColors,
    id: impl Into<ElementId>,
    label: &'static str,
    primary: bool,
) -> Stateful<Div> {
    crate::button::button(id, label)
        .px_3()
        .py(px(3.))
        .rounded_md()
        .flex_none()
        .text_size(crate::theme::ui_text(cx))
        .map(|s| crate::button::colors(s, ui, primary))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .child(label)
}

fn row() -> Div {
    div().flex().flex_none().items_center().gap_2()
}

/// A row whose items go to the next line where the page is too narrow for them.
fn wrapping() -> Div {
    row().flex_initial().min_w_0().flex_wrap()
}

fn choice(
    cx: &App,
    ui: UiColors,
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
) -> Stateful<Div> {
    button_with_id(cx, ui, id, label, false)
        .text_color(rgb(ui.muted))
        .when(selected, |s| {
            s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
        })
}

// Two tones stay visible over accents, controls and any swatch color.
fn focus_ring(ui: UiColors) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded_md()
        .border_2()
        .border_color(rgb(ui.text))
        .child(
            div()
                .size_full()
                .rounded_md()
                .border_1()
                .border_color(rgb(ui.panel)),
        )
}

fn divider(ui: UiColors) -> Div {
    div().h(px(1.)).bg(rgb(ui.border))
}

#[track_caller]
fn label(cx: &App, ui: UiColors, text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(crate::theme::ui_text(cx))
        .text_color(rgb(ui.muted))
        .child(crate::speech::text(text))
}

pub(super) fn help_text(cx: &App, ui: UiColors) -> Div {
    let size = (crate::theme::ui_text(cx) - px(1.)).max(px(10.));
    let tint = Color(ui.muted).mix(Color(ui.link), 35);
    div().text_size(size).text_color(rgb(tint.0))
}

impl Editor {
    fn mark(&self, control: Control, el: Stateful<Div>) -> Stateful<Div> {
        el.when(self.cursor == Some(control), |s| {
            s.relative()
                .when(self.menu.is_none(), |s| s.aria_active_descendant())
                .child(focus_ring(self.options.colors().ui()))
        })
    }

    fn text_field(&self, control: Control, cx: &Context<SettingsWindow>) -> Div {
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .on_any_mouse_down(cx.listener(move |tabs, _, _, cx| {
                let p = &mut tabs.editor;
                p.cursor = Some(control);
                cx.notify();
            }))
            .child(self.field(control).clone())
            .when(self.cursor == Some(control), |s| {
                s.child(focus_ring(self.options.colors().ui()))
            })
    }

    fn command(
        &self,
        control: Control,
        el: Stateful<Div>,
        cx: &Context<SettingsWindow>,
    ) -> Stateful<Div> {
        let activate = cx.listener(move |tabs: &mut SettingsWindow, _, w, cx| {
            tabs.activate_preference(control, w, cx)
        });
        let open = match control {
            Control::Language => self.languages.is_some(),
            Control::Spectrum => self.spectrum.is_some(),
            _ => self.menu.is_some_and(|(menu, _)| menu.control() == control),
        };
        self.mark(control, crate::button::opener(el, open, activate))
    }

    fn choices(
        &self,
        control: Control,
        names: impl IntoIterator<Item = &'static str>,
        cx: &Context<SettingsWindow>,
    ) -> Vec<Stateful<Div>> {
        let ui = self.options.colors().ui();
        let current = self.choice(control).map(|(at, _)| at);
        names
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                let on = current == Some(i);
                // Several settings of a page have the same names, such as Off and On.
                let id = (ElementId::from(("choice", control as usize)), name);
                let el = choice(cx, ui, id, name, on).on_click(
                    cx.listener(move |tabs, _, w, cx| tabs.pick_preference(control, i, w, cx)),
                );
                let el = el
                    .aria_label(keys::words(format!("{} · {name}", tr(control.name()))))
                    .aria_toggled(on.into());
                if on { self.mark(control, el) } else { el }
            })
            .collect()
    }

    fn ansi_samples(&self, cx: &Context<SettingsWindow>) -> Div {
        let colors = self.options.terminal().ansi;
        div()
            .flex()
            .gap(px(2.))
            .children(colors.into_iter().enumerate().map(|(i, color)| {
                let slot = 6 + i;
                crate::button::button(("ansi", i), format!("ANSI {i}  ·  #{:06x}", color.0))
                    .aria_selected(self.layer == Layer::Terminal && self.selected == slot)
                    .flex_1()
                    .h(px(16.))
                    .rounded_sm()
                    .bg(rgb(color.0))
                    .border_1()
                    .border_color(rgb(color.mix(Color(0xffffff), 15).0))
                    .when(
                        self.layer == Layer::Terminal && self.selected == slot,
                        |s| s.border_2().border_color(rgb(color.ink(0xffffff))),
                    )
                    .hover(|s| s.border_2().border_color(rgb(color.ink(0xffffff))))
                    .tooltip(tip(format!("ANSI {i}  ·  #{:06x}", color.0)))
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, w, cx| {
                            p.layer = Layer::Terminal;
                            p.choose(slot, w, cx)
                        })
                    }))
            }))
    }

    fn code_preview(&self) -> Div {
        use std::{ops::Range, sync::LazyLock};
        const SAMPLE: &str = "fn greet(n: u32) {   // Rust\n    println!(\"Hello {}\", n + 1);\n}";
        static SPANS: LazyLock<Vec<(Range<usize>, Ink)>> =
            LazyLock::new(|| crate::views::data::syntax::highlight("Rust", SAMPLE));
        let theme = self.options.code();
        let palette = theme.syntax;
        let sample =
            gpui::StyledText::new(SAMPLE).with_highlights(SPANS.iter().map(|(range, ink)| {
                (
                    range.clone(),
                    palette.paint(*ink, theme.background.is_light()).into(),
                )
            }));
        let size = f32::from(self.options.editor_size);
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .px_3()
            .py(px(3.))
            .font(Face::Editor.font(&self.options))
            .text_size(px(size))
            .line_height(px(size + 6.))
            .bg(rgb(theme.background.0))
            .text_color(rgb(theme.foreground.0))
            .child(sample)
    }

    fn preview(&self, appearance: bool, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let t = *self.options.colors();
        let tab = |view: Preview, text: &'static str, surface: Color| {
            let selected = self.preview == view;
            let bg = if selected { surface } else { t.tab };
            div()
                .id(("preview-tab", view as usize))
                .role(Role::Tab)
                .aria_label(text)
                .aria_selected(selected)
                .cursor_pointer()
                .px_3()
                .py(px(3.))
                .min_w_0()
                .truncate()
                .rounded_t_md()
                .bg(rgb(bg.0))
                .text_color(rgb(bg.ink(0xd9e2ef)))
                .when(!selected, |d| {
                    d.hover(|d| d.bg(rgb(bg.mix(t.accent, 18).0)))
                })
                .on_click(cx.listener(move |tabs, _, _, cx| {
                    tabs.editor.preview = view;
                    cx.notify();
                }))
                .child(text)
        };
        let term = self.options.terminal();
        let font = self.options.font_size as f32;
        let terminal = || {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .justify_center()
                .px_3()
                .py_2()
                .font(Face::Terminal.font(&self.options))
                .text_size(px(font))
                .line_height(px(font * 1.25))
                .text_color(rgb(term.foreground.0))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().text_color(rgb(t.accent.0)).child("$"))
                        .child(div().truncate().child("cargo test")),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(rgb(term.ansi[2].0))
                        .child("test result: ok"),
                )
                .when(appearance, |s| {
                    s.child(self.ansi_samples(cx).max_w(px(326.)).mt_2())
                })
        };
        let chat_font = f32::from(self.options.chat_size);
        let chat = || {
            div()
                .font(Face::Chat.font(&self.options))
                .text_size(px(chat_font))
                .line_height(px(chat_font + 6.))
                .flex_1()
                .min_w_0()
                .py_2()
                .px(if self.options.full_width {
                    px(8.)
                } else {
                    px(22.)
                })
                .bg(rgb(t.chat.0))
                .child(
                    div()
                        .flex()
                        .when(!self.options.chat_one_side, |s| s.justify_end())
                        .child(
                            div()
                                .when(self.options.chat_wide_bubbles, |s| s.flex_1())
                                .min_w_0()
                                .rounded_xl()
                                .px_3()
                                .py(px(3.))
                                .truncate()
                                .bg(rgb(t.message.0))
                                .text_color(rgb(t.message.ink(0xe4efff)))
                                .child(tr("Review changes")),
                        ),
                )
                .child(
                    div().mt_1().p_1().rounded_md().bg(rgb(t.composer.0)).child(
                        row()
                            .rounded_md()
                            .px_2()
                            .bg(rgb(t.input.0))
                            .text_color(rgb(t.input.ink(0xd9e2ef)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font(Face::Input.font(&self.options))
                                    .text_size(px(f32::from(self.options.composer_size)))
                                    .line_height(px(f32::from(self.options.composer_size) + 6.))
                                    .child(tr("Ask a question")),
                            )
                            .child(
                                div()
                                    .size(px(24.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_md()
                                    .bg(rgb(t.accent.0))
                                    .text_color(rgb(t.accent.ink(0xffffff)))
                                    .child(crate::icon!("arrow-up", 16.)),
                            ),
                    ),
                )
        };
        let footer = self.preview == Preview::Chat && !self.options.chat_hide_status;
        div()
            .flex_none()
            .font(Face::Interface.font(&self.options))
            .text_size(px(self.options.ui_size.into()))
            .rounded_lg()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(ui.border))
            .bg(rgb(term.background.0))
            .child(
                row()
                    .pt_2()
                    .px_2()
                    .bg(rgb(t.toolbar.0))
                    .child(tab(Preview::Terminal, tr("Terminal"), term.background))
                    .child(tab(Preview::Chat, tr("Chat"), t.chat))
                    .child(tab(
                        Preview::Editor,
                        tr("Editor"),
                        self.options.code().background,
                    )),
            )
            .child(div().flex().min_h(px(82.)).child(match self.preview {
                Preview::Terminal => terminal(),
                Preview::Chat => chat(),
                Preview::Editor => self.code_preview(),
            }))
            .child(
                row()
                    .px_3()
                    .h(px(self.options.bar_height()))
                    .bg(rgb(t.status.0))
                    .text_color(rgb(t.status.ink(0xa6b8cf)))
                    .child(
                        self.options
                            .status_bar(div())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(if self.preview == Preview::Editor {
                                format!("main.rs   ·   {}", tr("Live preview"))
                            } else {
                                format!("PTY 1   ·   {}", tr("Live preview"))
                            }),
                    )
                    .when(footer, |r| {
                        r.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .px_2()
                                .font(Face::Status.font(&self.options))
                                .text_size(px(f32::from(self.options.status_size)))
                                .line_height(px(f32::from(self.options.status_size) + 9.))
                                .child("ACP   ·   1200 / 8192   ·   15%"),
                        )
                    }),
            )
    }

    fn stepper(&self, control: Control, titled: bool, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let name = tr(control.name());
        let mut options = self.options.clone();
        let (value, range, _) = control.level(&mut options).unwrap();
        let value = *value;
        let (width, text) = if control == Control::Opacity {
            (60., format!("{value}%"))
        } else {
            (21., value.to_string())
        };
        let step = |up: bool| {
            let limit = if up { *range.end() } else { *range.start() };
            div()
                .id(("step", 2 * control as usize + usize::from(up)))
                .role(Role::Button)
                .aria_label(msg(
                    if up { "Increase {}" } else { "Decrease {}" },
                    &[&name],
                ))
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .bg(rgb(ui.control))
                .child(if up {
                    crate::icon!("plus", 16.)
                } else {
                    crate::icon!("minus", 16.)
                })
                .map(|s| {
                    if value == limit {
                        crate::button::disabled(s).opacity(0.45)
                    } else {
                        s.cursor_pointer()
                            .hover(|s| s.bg(rgb(ui.hover)))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                tabs.edit_preferences(w, cx, |p, _, _| p.adjust(control, up))
                            }))
                    }
                })
        };
        let group = row()
            .id(("stepper", control as usize))
            .role(Role::SpinButton)
            .aria_label(format!("{name} · {text}"))
            .when(titled, |s| s.my_2())
            .child(step(false))
            .child(
                div()
                    .min_w(px(width))
                    .whitespace_nowrap()
                    .text_center()
                    .child(text),
            )
            .child(step(true));
        div()
            .flex_none()
            .when(titled, |s| {
                s.ml_2()
                    .child(label(cx, ui, name).id(("title", control as usize)))
            })
            .child(self.mark(control, group))
    }

    fn apply_item(
        &mut self,
        menu: Menu,
        index: usize,
        w: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) {
        self.menu = None;
        match menu {
            Menu::Theme(l) => {
                if l == Layer::Terminal {
                    self.library.preserve_editor(&mut self.options);
                }
                let id = self.theme_id(l, index);
                if let Err(e) = self.options.select_family(l, &id, &self.library) {
                    self.error = Some(e.to_string());
                    return;
                }
                self.edit_layer(l, cx);
                self.choose(0, w, cx);
            }
            Menu::Icons => {
                let id = self.icon_library.list().nth(index).unwrap().0;
                self.select_icons(id);
            }
            Menu::Closing(c) => {
                self.chosen(c);
                let policy = if c == Control::CloseTab {
                    &mut self.options.close_tab
                } else {
                    &mut self.options.close_window
                };
                *policy = ClosePolicy::ALL[index];
            }
            Menu::Rule(c) => {
                self.chosen(c);
                if let Some(rule) = self.options.rule_mut(c) {
                    *rule = Rule::ALL[index];
                }
            }
            Menu::Cursor => {
                self.chosen(Control::CursorShape);
                self.options.cursor_shape = CursorShape::ALL[index];
            }
            Menu::Sound => match sound::names().nth(index) {
                Some(name) => self.choose_sound(name.into(), cx),
                None => SettingsWindow::choose_path(false, Editor::choose_sound, w, cx),
            },
            Menu::Color => {
                self.preview = self.layer.preview(index);
                self.choose(index, w, cx);
            }
        }
    }

    fn choose_sound(&mut self, sound: String, cx: &mut Context<SettingsWindow>) {
        self.options.notification_sound = sound;
        self.chosen(Control::NotificationSound);
        self.play_sound(cx);
    }

    fn play_sound(&mut self, cx: &mut Context<SettingsWindow>) {
        self.error = None;
        let tried = &self.options.notification_sound;
        let saved = &cx.global::<Preferences>().notification_sound;
        sound::keep(saved, Some(tried), cx);
        let source = sound::Source::named(tried);
        self.playing = source.map(|source| {
            let playing = sound::play(source, cx);
            cx.spawn(async move |this, cx| {
                if let Err(e) = playing.await {
                    let _ = this.update(cx, |settings, cx| {
                        settings.editor.error = Some(e.to_string());
                        cx.notify();
                    });
                }
            })
        });
        cx.notify();
    }

    fn dropdown(&self, menu: Menu, titled: bool, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let current = menu.current(self);
        let (label_text, keys) = match menu {
            Menu::Theme(Layer::Ui) => ("Color scheme", "Alt+1"),
            Menu::Theme(Layer::Terminal) => ("Terminal theme", "Alt+7"),
            Menu::Theme(Layer::Editor) => ("Editor theme", "Alt+6"),
            Menu::Icons => (Control::FileIcons.name(), ""),
            Menu::Closing(c) | Menu::Rule(c) => (c.name(), ""),
            Menu::Cursor => ("Cursor shape", ""),
            Menu::Sound => (Control::NotificationSound.name(), ""),
            Menu::Color => ("Color target", "Alt+2"),
        };
        let item = |name: String, color: Color, index: Option<usize>| {
            let swatch = div().size(px(15.));
            let preview = match (menu, index) {
                (Menu::Cursor, Some(i)) => {
                    let block = div().h_full().w(px(9.));
                    swatch
                        .flex()
                        .justify_center()
                        .child(match CursorShape::ALL[i] {
                            CursorShape::SolidBlock => block.bg(rgb(color.0)),
                            CursorShape::HollowBlock => block.border_1().border_color(rgb(color.0)),
                            CursorShape::VerticalBar => block.w(px(2.)).bg(rgb(color.0)),
                        })
                }
                _ => swatch
                    .rounded_sm()
                    .border_1()
                    .border_color(rgb(ui.border))
                    .bg(rgb(color.0)),
            };
            row()
                .when(
                    !matches!(
                        menu,
                        Menu::Closing(_) | Menu::Rule(_) | Menu::Icons | Menu::Sound
                    ),
                    |r| r.child(preview),
                )
                .child(div().flex_1().min_w_0().truncate().child(name))
        };
        let option = |i: usize| match menu {
            Menu::Theme(l) => self.theme_option(l, i),
            Menu::Icons => (
                self.icon_library.list().nth(i).unwrap().1.to_owned(),
                Color(ui.text),
            ),
            Menu::Closing(_) | Menu::Rule(_) | Menu::Cursor | Menu::Sound => (
                tr(&menu.control().spec().options[i]).to_owned(),
                Color(ui.text),
            ),
            Menu::Color => {
                let mut p = self.options.raw();
                let (name, c) = self.layer.slot(&mut p, i);
                (name, *c)
            }
        };
        let (name, color) = match current {
            Some(i) if menu == Menu::Sound && i + 1 == menu.len(self) => {
                let path = std::path::Path::new(&self.options.notification_sound);
                let name = path.file_name().unwrap_or(path.as_os_str());
                (name.to_string_lossy().into_owned(), Color(ui.text))
            }
            Some(i) if !matches!(menu,Menu::Theme(l) if self.modified(l)) => option(i),
            _ => (tr("Custom").to_owned(), self.options.colors().accent),
        };
        let open = self.menu.is_some_and(|(m, _)| m == menu);
        let trigger = row()
            .id(label_text)
            .role(Role::Button)
            .aria_label(format!("{} · {name}", tr(label_text)))
            .aria_expanded(open)
            .when(titled, |s| s.mt_1())
            .h(if menu == Menu::Color {
                Draft::field_height(cx)
            } else {
                px(35.)
            })
            .px_3()
            .cursor_pointer()
            .bg(rgb(ui.control))
            .border_1()
            .border_color(rgb(ui.border))
            .when(open, |s| s.border_color(rgb(ui.accent)))
            .rounded_md()
            .hover(|s| s.bg(rgb(ui.hover)).border_color(rgb(ui.accent)))
            .when(!keys.is_empty(), |s| {
                s.tooltip(tip(format!("{name}    {}", shortcut(keys))))
            })
            .child(item(name, color, current).flex_1().min_w_0())
            .child(crate::icon!("chevron-down", 15.).text_color(rgb(ui.muted)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        let mut field = div()
            .relative()
            .flex_1()
            .min_w_0()
            .when(titled, |s| {
                s.child(
                    label(cx, ui, tr(label_text))
                        .id(gpui::SharedString::from(format!("{label_text}-title")))
                        .truncate()
                        .tooltip(tip(tr(label_text))),
                )
            })
            .child(self.command(menu.control(), trigger, cx));
        if let Some((open, at)) = self.menu
            && menu == open
        {
            let mut list = div()
                .id("color-list")
                .role(Role::ListBox)
                .aria_label(tr(label_text))
                .aria_size_of_set(menu.len(self))
                .occlude()
                .w(crate::theme::ui_width(cx, 224.).max(px(208.)))
                .max_h(px(236.))
                .p_1()
                .rounded_lg()
                .shadow_lg()
                .bg(rgb(ui.popup))
                .text_color(rgb(Color(ui.popup).ink(ui.text)))
                .border_1()
                .border_color(rgb(ui.border))
                .track_scroll(&self.menu_scroll)
                .overflow_y_scroll()
                .on_mouse_down_out(cx.listener(|tabs, _, w, cx| {
                    tabs.edit_preferences(w, cx, |p, _, _| p.menu = None)
                }));
            for i in 0..menu.len(self) {
                let (name, color) = option(i);
                list = list.child(
                    item(name.clone(), color, Some(i))
                        .id(("color-option", i))
                        .role(Role::ListBoxOption)
                        .tooltip(tip(name.clone()))
                        .aria_label(name.clone())
                        .aria_selected(current == Some(i))
                        .aria_position_in_set(i)
                        .said_when(at == i, name)
                        .px_2()
                        .min_h(px(32.))
                        .rounded_md()
                        .when(at == i, |d| d.bg(rgb(ui.selected)).text_color(rgb(ui.text)))
                        .when(current == Some(i), |d| d.child(crate::icon!("check", 16.)))
                        .hover(|d| d.bg(rgb(ui.hover)).text_color(rgb(ui.text)))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |tabs, _, w, cx| {
                            tabs.edit_preferences(w, cx, |p, w, cx| p.apply_item(menu, i, w, cx))
                        })),
                );
            }
            field = field.child(
                div().absolute().left_0().top_full().child(
                    gpui::deferred(
                        gpui::anchored()
                            .snap_to_window_with_margin(px(6.))
                            .child(list)
                            .children(crate::scrollbar::vertical(&self.menu_scroll, cx)),
                    )
                    .priority(2),
                ),
            );
        }
        field
    }

    fn remove_permission(&mut self, i: usize) {
        let saved = &mut self.options.agent_permissions;
        if i < saved.len() {
            saved.remove(i);
        }
        self.permission = self.permission.min(saved.len().saturating_sub(1));
    }

    fn saved_permissions(&self, cx: &Context<SettingsWindow>) -> Div {
        let ui = self.options.colors().ui();
        let saved = &self.options.agent_permissions;
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(label(cx, ui, tr(&Control::AgentPermissions.spec().title)))
            .when(saved.is_empty(), |list| {
                list.child(div().text_color(rgb(ui.muted)).child(crate::speech::text(tr("None"))))
            })
            .children(saved.iter().enumerate().map(|(i, permission)| {
                let text = format!(
                    "{} · {}",
                    agent_title(&permission.agent),
                    kind(permission.level)
                );
                row()
                    .id(("permission", i))
                    .child(div().min_w_0().truncate().child(text.clone()))
                    .child({
                        let remove = button(cx, ui, tr("Remove"))
                            .aria_label(format!("{} · {text}", tr("Remove")))
                            .on_click(cx.listener(move |settings, _, _, cx| {
                                settings.editor.remove_permission(i);
                                cx.notify();
                            }));
                        // The list is one stop. The arrow keys choose in it.
                        if i == self.permission {
                            self.mark(Control::AgentPermissions, remove)
                        } else {
                            remove
                        }
                    })
            }))
            .child(help_text(cx, ui).whitespace_normal().child(crate::speech::text(tr(
                "Answers for a session are not in this list. Use gladterm permission list to see them and gladterm permission revoke to take them back.",
            ))))
            .child(help_text(cx, ui).whitespace_normal().child(crate::speech::text(tr(
                "These rules apply to agents that use the GladTerm command line. They prevent mistakes, but a program that runs as your user can bypass them. Only you can answer an approval request of another agent.",
            ))))
    }

    pub(super) fn scroll_top(&self) {
        self.scroll.set_offset(Default::default());
    }
    pub(super) fn scroll_handle(&self) -> &gpui::ScrollHandle {
        &self.scroll
    }
    pub(super) fn scroll_page(&self) -> Stateful<Div> {
        div()
            .id("settings-scroll")
            .map(crate::tabs::settings_window::scroll_gutter)
            .track_scroll(&self.scroll)
            .min_h_0()
            .overflow_y_scroll()
    }

    /// `titled` is off where a heading above already names the control.
    pub(super) fn widget(&self, c: Control, titled: bool, cx: &Context<SettingsWindow>) -> Div {
        let spec = c.spec();
        let ui = self.options.colors().ui();
        let name = tr(&spec.title);
        match spec.widget {
            Widget::Colors => self.theme_field(c, cx),
            Widget::Icons => self.icon_field(cx),
            Widget::Dropdown if c == Control::NotificationSound => {
                let play = button(cx, ui, tr("Play"))
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(35.))
                    .child(crate::icon!("play", 14.));
                row()
                    .flex_1()
                    .flex_wrap()
                    .items_end()
                    .child(
                        self.dropdown(Menu::Sound, titled, cx)
                            .min_w(crate::theme::ui_width(cx, 180.))
                            .max_w(crate::theme::ui_width(cx, 260.)),
                    )
                    .when(self.options.notification_sound != sound::OFF, |s| {
                        s.child(self.command(Control::PlaySound, play, cx))
                    })
            }
            Widget::Dropdown => self
                .dropdown(
                    match c {
                        Control::CursorShape => Menu::Cursor,
                        Control::CloseTab | Control::CloseWindow => Menu::Closing(c),
                        _ => Menu::Rule(c),
                    },
                    titled,
                    cx,
                )
                .map(|field| match c {
                    Control::CursorShape | Control::CloseTab | Control::CloseWindow => {
                        field.max_w(crate::theme::ui_width(cx, 260.))
                    }
                    // The names of the rules are longer. They wrap to one column.
                    _ => field
                        .min_w(crate::theme::ui_width(cx, 290.))
                        .max_w(crate::theme::ui_width(cx, 400.)),
                }),
            Widget::Permissions => self.saved_permissions(cx),
            Widget::Language => self.language_choices(cx).flex_1(),
            Widget::Stepper => self.stepper(c, titled, cx),
            Widget::Button if c == Control::ScreenshotFolder => {
                let folder = &self.options.screenshot_folder;
                let choose = tr("Choose folder…");
                wrapping()
                    .child(label(cx, ui, name).id(("title", c as usize)))
                    .child(div().min_w_0().truncate().text_color(rgb(ui.muted)).child(
                        if folder.is_empty() {
                            "Pictures/GladTerm".to_owned()
                        } else {
                            folder.clone()
                        },
                    ))
                    .child(self.command(c, button(cx, ui, choose), cx))
                    .when(!folder.is_empty(), |s| {
                        let reset = button(cx, ui, tr("Reset"));
                        s.child(self.command(Control::ScreenshotReset, reset, cx))
                    })
            }
            Widget::Button if c == Control::CheckNow => {
                let updates = cx.global::<Updates>();
                wrapping()
                    .child(self.command(c, button(cx, ui, name), cx))
                    .when_some(updates.message(), |s, text| {
                        s.child(
                            div()
                                .min_w_0()
                                .text_size(crate::theme::ui_text(cx))
                                .text_color(rgb(ui.muted))
                                .child(crate::speech::news(text)),
                        )
                    })
                    .when_some(updates.newer(), |s, release| {
                        let page = release.page();
                        s.child(
                            button(cx, ui, tr("Open release page"))
                                .on_click(move |_, _, cx| cx.open_url(&page)),
                        )
                    })
            }
            Widget::Button
                if matches!(c, Control::RestartWindow | Control::RestartService)
                    && super::restart::State::get(cx) != super::restart::State::Idle =>
            {
                let handing = super::restart::State::get(cx) == super::restart::State::Leaving;
                row().child(label(
                    cx,
                    ui,
                    if handing { tr("Restarting…") } else { name },
                ))
            }
            Widget::Button => wrapping()
                .child(self.command(c, button(cx, ui, name), cx))
                .when_some(
                    self.service_note.filter(|_| c == Control::RestartService),
                    |s, text| s.child(label(cx, ui, tr(text)).min_w_0().whitespace_normal()),
                ),
            Widget::Checkbox => {
                let on = self.choice(c).unwrap().0 == 1;
                let check = row()
                    .id(("checkbox", c as usize))
                    .role(Role::CheckBox)
                    .aria_label(name)
                    .aria_toggled(on.into())
                    .cursor_pointer()
                    .rounded_md()
                    .py(px(3.))
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(crate::icons::checkbox(on, ui))
                    .child(div().min_w_0().whitespace_normal().child(name))
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.pick_preference(c, usize::from(!on), w, cx)
                    }));
                div().min_w_0().child(self.mark(c, check))
            }
            Widget::Toggle if c == Control::Blur => div()
                .flex_none()
                .min_w(crate::theme::ui_text(cx) * 8.5)
                .child(label(cx, ui, name).id(("title", c as usize)))
                .child(
                    row().my_2().children(
                        self.choices(c, ["Off", "On"].map(tr), cx)
                            .into_iter()
                            .map(|s| s.tooltip(tip(shortcut("Alt+5")))),
                    ),
                ),
            Widget::Toggle | Widget::Choice => {
                let names = if spec.widget == Widget::Toggle {
                    vec![tr("Off"), tr("On")]
                } else {
                    spec.options.iter().map(|s| tr(s)).collect()
                };
                wrapping()
                    .when(titled, |s| {
                        s.child(
                            div()
                                .id(("title", c as usize))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(crate::speech::text(name)),
                        )
                    })
                    .children(
                        self.choices(c, names, cx).into_iter().map(|s| {
                            s.when(c == Control::Mode, |s| s.tooltip(tip(shortcut("Alt+4"))))
                        }),
                    )
            }
            Widget::Glyphs => row()
                .flex_1()
                .flex_wrap()
                .gap_1()
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(name))
                .children(self.choices(c, spec.options.iter().map(|name| tr(name)), cx))
                .child(
                    div()
                        .ml_2()
                        .flex_none()
                        .font(self.options.region_preview())
                        .text_size(crate::theme::ui_text(cx))
                        .child("门骨直令海漢"),
                ),
            Widget::Font => {
                let roles = self
                    .choices(Control::Face, spec.options.iter().map(|name| tr(name)), cx)
                    .into_iter()
                    .enumerate()
                    .map(|(i, s)| {
                        s.px(px(6.))
                            .tooltip(tip(keys::label(&format!("Alt+{}", i + 1)).into_owned()))
                    });
                div()
                    .flex_1()
                    .min_w_0()
                    .child(row().flex_wrap().gap_1().children(roles))
                    .children((0..3).map(|i| self.font_dropdown(i, cx)))
            }
            // The window draws the logo and links above the form.
            Widget::About => div(),
            _ => unreachable!("dedicated settings editor"),
        }
    }

    pub(super) fn render(
        &self,
        card: Div,
        page: Page,
        help: bool,
        header: Option<Div>,
        cx: &Context<SettingsWindow>,
    ) -> Div {
        let ui = self.options.colors().ui();
        if page == Page::Acp {
            return self
                .agents
                .as_ref()
                .unwrap()
                .render(card, &self.installed, ui, cx);
        }
        let mut body = self.scroll_page().children(header);
        let section = Section::of(page);
        for (i, group) in section.rows.iter().enumerate() {
            let content = if group.preview {
                div()
                    .font(Face::Interface.font(&self.options))
                    .when(page == Page::Appearance, |s| {
                        // Below the tools, so that they do not move during an edit.
                        s.child(self.color_tools(cx))
                            .children(self.custom_notes(cx))
                    })
                    .child(self.preview(page == Page::Appearance, cx))
            } else if group.divider {
                divider(ui).my_2()
            } else {
                let items = group
                    .items
                    .iter()
                    .copied()
                    .filter(|id| id.visible(self.face));
                let line = row()
                    .when(group.wrap, |r| r.flex_wrap())
                    .when(group.spread, |r| r.justify_between())
                    .when(!group.heading.is_empty(), |r| {
                        r.child(
                            div()
                                .flex_1()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr(&group.heading)),
                        )
                    })
                    .children(items.clone().map(|id| {
                        let titled = section.heading(i) != id.spec().title;
                        self.widget(id, titled, cx)
                    }));
                let line = line.when_some(
                    group.items.iter().copied().find(|id| {
                        id.visible(self.face)
                            && id.spec().widget == Widget::Stepper
                            && id.font_role().is_some()
                    }),
                    |line, size| {
                        let face = size.font_role().unwrap();
                        let px_size = face.size(&self.options);
                        line.child(
                            div()
                                .flex_1()
                                // Beside long labels it moves to the next line.
                                .min_w(px(200.))
                                .pl_3()
                                .flex()
                                .flex_wrap()
                                .font(face.font(&self.options))
                                .text_size(px(px_size))
                                .line_height(px(px_size * 1.4))
                                // Separate runs keep the RTL samples in place.
                                .children(
                                    [
                                        "Aa 0O 1Il",
                                        "4!=9",
                                        "-> => fti",
                                        "éü",
                                        "Łč",
                                        "ộđ",
                                        "Жя",
                                        "Ωλ",
                                        "أب",
                                        "אב",
                                        "नि",
                                        "กข",
                                        "门骨直令海漢",
                                        "あア",
                                        "한글",
                                        "🙂 👩‍💻",
                                    ]
                                    .into_iter()
                                    .map(|sample| div().flex_none().mr_2().child(sample)),
                                ),
                        )
                    },
                );
                div().child(line).when(help, |d| {
                    d.children(items.map(|id| {
                        let spec = id.spec();
                        help_text(cx, ui)
                            .id(("help", id as usize))
                            .child(crate::speech::text(format!(
                                "{} · {}",
                                tr(&spec.title),
                                tr(&spec.description)
                            )))
                            .mt_1()
                    }))
                })
            };
            // A divider keeps its own distance unless the form gives another.
            body = body.child(content.when(group.top != 0., |s| s.mt(px(group.top))));
        }
        self.frame(card, body, Some(page), cx)
    }

    pub(super) fn frame(
        &self,
        card: Div,
        body: Stateful<Div>,
        page: Option<Page>,
        cx: &Context<SettingsWindow>,
    ) -> Div {
        let ui = self.options.colors().ui();
        let error = self.failure().filter(|_| !self.picker.suggesting());
        let status = error.cloned().or_else(|| {
            (page == Some(Page::Appearance) && self.options.background_blur).then(|| {
                tr(if self.options.background_opacity == 100 {
                    "Lower background opacity below 100% to see blur."
                } else {
                    "Desktops without blur support show transparency only."
                })
                .to_owned()
            })
        });
        let reset =
            button(cx, ui, tr("Reset")).tooltip(tip(tr("Restore defaults for this category")));
        let save = primary_button(cx, ui, tr("Save")).tooltip(tip(shortcut("Ctrl+S")));
        let actions = row()
            .when(page.is_some(), |r| {
                r.child(self.command(Control::Reset, reset, cx))
            })
            .when_some(status, |r, status| {
                r.child(
                    div()
                        .min_w_0()
                        .text_size(crate::theme::ui_text(cx))
                        .text_color(rgb(if error.is_some() { ui.error } else { ui.muted }))
                        .child(crate::speech::news(status)),
                )
            })
            .child(div().flex_1())
            .child(self.command(Control::Cancel, button(cx, ui, tr("Cancel")), cx))
            .child(self.command(Control::Save, save, cx));
        card.bg(rgb(ui.panel))
            .text_color(rgb(ui.text))
            .capture_any_mouse_down(cx.listener(|tabs, _, _, cx| {
                let p = &mut tabs.editor;
                if p.cursor.take().is_some() {
                    cx.notify();
                }
            }))
            .child(body.flex_1())
            .children(crate::scrollbar::vertical(&self.scroll, cx))
            .child(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_keeps_remembered_choices_and_refuses_other_changes_on_disk() {
        let opened = Preferences::default();
        let mut options = opened.clone();
        options.wheel_lines = 7;
        let save = |options: &Preferences, disk: &Preferences, current: &Preferences| {
            merge_saved(options, &opened, disk, current, &Default::default())
        };
        assert!(save(&options, &opened, &opened).unwrap() == options);

        // The main window remembered both choices in the file and in memory.
        let mut disk = opened.clone();
        disk.editor_wrap = !opened.editor_wrap;
        disk.close_tab = ClosePolicy::Keep;
        let merged = save(&options, &disk, &disk).unwrap();
        assert!(merged.editor_wrap == disk.editor_wrap && merged.close_tab == ClosePolicy::Keep);
        assert_eq!(merged.wheel_lines, 7);
        options.close_tab = ClosePolicy::End;
        let merged = save(&options, &disk, &disk).unwrap();
        assert!(merged.close_tab == ClosePolicy::End);
        // A reload installed the disk value globally while the same field was edited.
        let conflicts = ["close_tab".to_owned()].into();
        assert!(merge_saved(&options, &opened, &disk, &disk, &conflicts).is_none());
        let mut resolved = options.clone();
        resolved.close_tab = opened.close_tab;
        let merged = merge_saved(&resolved, &opened, &disk, &disk, &conflicts).unwrap();
        assert!(merged.close_tab == ClosePolicy::Keep);
        // The file has an entry that this version does not know.
        let newer = Preferences::parse(br#"{"future": 1}"#, "settings.json");
        let mut newer_disk = opened.clone();
        newer_disk.kept = newer.unwrap().0.kept;
        let merged = save(&options, &newer_disk, &newer_disk).unwrap();
        assert!(merged.kept == newer_disk.kept);
        let other = Preferences::parse(br#"{"other": 1}"#, "settings.json");
        let mut edited = options.clone();
        edited.kept = other.unwrap().0.kept;
        assert!(save(&edited, &newer_disk, &newer_disk).is_none());
        assert!(save(&edited, &opened, &opened).unwrap().kept == edited.kept);
        // Another program chose a different value for the same option.
        assert!(save(&options, &disk, &opened).is_none());

        let mut disk = opened.clone();
        disk.font_size += 1;
        assert!(save(&options, &disk, &opened).is_none());
        // The previous attempt wrote the file before it failed.
        assert!(save(&options, &options, &opened).is_some());
    }

    #[test]
    fn every_switch_changes_exactly_its_setting() {
        let before = Preferences::default();
        for (&control, field) in &catalog::CATALOG.fields {
            let mut p = before.clone();
            if let Some(on) = control.flag(&mut p) {
                *on = !*on;
                assert_eq!(outside::changed(&before, &p), [field.value.as_str()]);
            } else {
                let switch = matches!(field.widget, Widget::Toggle | Widget::Checkbox);
                assert!(!switch, "{control:?}");
            }
        }
    }

    #[test]
    fn steppers_accept_exactly_the_saved_ranges() {
        for &control in catalog::CATALOG.fields.keys() {
            let mut p = Preferences::default();
            let Some((_, range, _)) = control.level(&mut p) else {
                continue;
            };
            let (low, high) = range.into_inner();
            for (value, valid) in [
                (low - 1, false),
                (low, true),
                (high, true),
                (high + 1, false),
            ] {
                *control.level(&mut p).unwrap().0 = value;
                assert_eq!(p.validate().is_ok(), valid, "{control:?} {value}");
            }
        }
    }
}
