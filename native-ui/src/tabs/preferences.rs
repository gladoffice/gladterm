//! Editing is local to this panel. Saving applies one complete snapshot to
//! the window. Preview never resizes a PTY or mutates a live adapter frame.
mod acp;
mod colors;
mod fonts;
mod language;

use super::{Panel, Tabs, toolbar::tip};
use crate::{
    chat_view::{Draft, TextEdit},
    fonts::Cjk,
    grid::Metrics,
    i18n::{Language, msg, set_language, tr},
    theme::{Appearance, Color, Preferences, Theme, UiColors},
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, MouseButton, Role, Stateful,
    Subscription, Window, div, prelude::*, px, rgb,
};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Terminal,
    Interface,
    Messages,
    Composer,
    Status,
}

impl Face {
    const ALL: [(Self, &'static str); 5] = [
        (Self::Terminal, "Terminal"),
        (Self::Interface, "Interface"),
        (Self::Messages, "Messages"),
        (Self::Composer, "Composer"),
        (Self::Status, "Status line"),
    ];

    fn family(self, p: &mut Preferences) -> &mut gpui::SharedString {
        match self {
            Self::Terminal => &mut p.font_family,
            Self::Interface => &mut p.ui_family,
            Self::Messages => &mut p.chat_family,
            Self::Composer => &mut p.composer_family,
            Self::Status => &mut p.status_family,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    Scheme,
    Color,
}

// Every stop on the Tab path. A group of choices or a stepper is one stop.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Control {
    Page,
    Close,
    Scheme,
    Target,
    Spectrum,
    Hex,
    Language,
    Blur,
    Opacity,
    WheelLines,
    Mode,
    Scrollbars,
    Face,
    Font,
    FontList,
    TerminalSize,
    InterfaceSize,
    ChatSize,
    InputSize,
    StatusSize,
    Width,
    Cjk,
    Reset,
    Cancel,
    Save,
}

// Follow the visual order. The number is the child of the scrolling page to reveal.
const APPEARANCE: &[(Control, usize)] = &[
    (Control::Page, 0),
    (Control::Close, 0),
    (Control::Scheme, 0),
    (Control::Target, 0),
    (Control::Spectrum, 0),
    (Control::Hex, 0),
    (Control::Language, 3),
    (Control::Blur, 4),
    (Control::Opacity, 4),
    (Control::WheelLines, 4),
    (Control::Mode, 5),
    (Control::Scrollbars, 5),
    (Control::Reset, 5),
    (Control::Cancel, 5),
    (Control::Save, 5),
];
const FONTS: &[(Control, usize)] = &[
    (Control::Page, 0),
    (Control::Close, 0),
    (Control::Face, 0),
    (Control::Font, 1),
    (Control::FontList, 1),
    (Control::TerminalSize, 3),
    (Control::InterfaceSize, 3),
    (Control::ChatSize, 3),
    (Control::InputSize, 3),
    (Control::StatusSize, 3),
    (Control::Width, 4),
    (Control::Cjk, 5),
    (Control::Reset, 4),
    (Control::Cancel, 4),
    (Control::Save, 4),
];

impl Control {
    // Group and stepper names. Buttons and fields label themselves.
    fn name(self) -> &'static str {
        match self {
            Self::Page => "Settings",
            Self::Language => "Language",
            Self::Blur => "Background blur",
            Self::Opacity => "Background opacity",
            Self::WheelLines => "Wheel lines",
            Self::Mode => "Color mode",
            Self::Scrollbars => "Vertical scrollbars",
            Self::Face => "Fonts & layout",
            Self::TerminalSize => "Terminal px",
            Self::InterfaceSize => "Interface px",
            Self::ChatSize => "Chat px",
            Self::InputSize => "Input px",
            Self::StatusSize => "Status px",
            Self::Width => "Chat width",
            Self::Cjk => "CJK",
            _ => "",
        }
    }

    fn level(self, p: &mut Preferences) -> Option<(&mut u8, RangeInclusive<u8>, u8)> {
        Some(match self {
            Self::Opacity => (
                &mut p.background_opacity,
                Preferences::BACKGROUND_OPACITY,
                5,
            ),
            Self::WheelLines => (&mut p.wheel_lines, 1..=20, 1),
            Self::TerminalSize => (&mut p.font_size, 10..=32, 1),
            Self::InterfaceSize => (&mut p.ui_size, 13..=17, 1),
            Self::ChatSize => (&mut p.chat_size, 12..=24, 1),
            Self::InputSize => (&mut p.composer_size, 12..=24, 1),
            Self::StatusSize => (&mut p.status_size, 10..=20, 1),
            _ => return None,
        })
    }
}

const SCHEMES: [&str; 8] = [
    "Sky",
    "Orchid",
    "Ember",
    "Classic",
    "Forest Green",
    "Ruby Red",
    "Lagoon",
    "Honey Gold",
];
const UI_COLORS: usize = 10;

impl Menu {
    fn control(self) -> Control {
        match self {
            Self::Scheme => Control::Scheme,
            Self::Color => Control::Target,
        }
    }

    fn len(self) -> usize {
        match self {
            Self::Scheme => SCHEMES.len(),
            Self::Color => UI_COLORS + 16,
        }
    }

    fn current(self, p: &Editor) -> Option<usize> {
        match self {
            Self::Scheme => SCHEMES
                .iter()
                .position(|name| preset(name, p.options.is_light()) == *p.options.colors()),
            Self::Color => Some(p.selected),
        }
    }
}

pub(super) struct Editor {
    // The keyboard position. A pointer press clears it until the next Tab.
    // On a text field that field has focus, otherwise the panel does.
    cursor: Option<Control>,
    menu: Option<(Menu, usize)>,
    spectrum: Option<colors::Spectrum>,
    picker: fonts::Picker,
    languages: Option<language::Picker>,
    acp: Option<acp::Form>,
    menu_scroll: gpui::ScrollHandle,
    // The main page edits the terminal. The Fonts page reuses the same picker.
    face: Option<Face>,
    options: Preferences,
    font: Entity<Draft>,
    hex: Entity<Draft>,
    selected: usize,
    families: Vec<String>,
    scroll: gpui::ScrollHandle,
    _inputs: [Subscription; 2],
    error: Option<String>,
}

fn preset(name: &str, light: bool) -> Theme {
    let tinted = |dark, day, base, text| {
        let accent = Color(if light { day } else { dark });
        let background = Color(if light { 0xffffff } else { base });
        Theme {
            accent,
            background,
            input: background,
            foreground: if light {
                Color(0x151515).mix(accent, 28)
            } else {
                Color(text)
            },
            chat: background.mix(accent, 3),
            status: background.mix(accent, 6),
            toolbar: background.mix(accent, 11),
            tab: background.mix(accent, 18),
            message: background.mix(accent, 15),
            composer: background.mix(accent, 9),
            ..if light {
                Theme::light()
            } else {
                Theme::default()
            }
        }
    };
    match (name, light) {
        ("Forest Green", _) => tinted(0x65e39b, 0x126239, 0x081710, 0xdaf6e4),
        ("Ruby Red", _) => tinted(0xff727c, 0xab1834, 0x1b0c11, 0xffe6e9),
        ("Lagoon", _) => tinted(0x4fe0dd, 0x006a70, 0x08171c, 0xd9f7f6),
        ("Honey Gold", _) => tinted(0xffcf5a, 0x805600, 0x191408, 0xfff0cc),
        ("Classic", false) => Theme {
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
        },
        ("Classic", true) => Theme {
            toolbar: Color(0xeeeeee),
            tab: Color(0xe1e1e1),
            status: Color(0xf5f5f5),
            foreground: Color(0x111111),
            background: Color(0xffffff),
            chat: Color(0xffffff),
            message: Color(0xeaeaea),
            composer: Color(0xf5f5f5),
            input: Color(0xffffff),
            ..Theme::light()
        },
        ("Orchid", true) => Theme {
            accent: Color(0x7442b5),
            toolbar: Color(0xeee7fb),
            tab: Color(0xe2d7f6),
            status: Color(0xf6f1fc),
            foreground: Color(0x392655),
            chat: Color(0xfbf9ff),
            message: Color(0xece0ff),
            composer: Color(0xf1edfa),
            ..Theme::light()
        },
        ("Ember", true) => Theme {
            accent: Color(0xa14115),
            toolbar: Color(0xfbe9de),
            tab: Color(0xf6ddce),
            status: Color(0xfdf2eb),
            foreground: Color(0x472b22),
            chat: Color(0xfffaf7),
            message: Color(0xffe6d7),
            composer: Color(0xfaf0ea),
            ..Theme::light()
        },
        (_, true) => Theme::light(),
        ("Orchid", false) => Theme {
            accent: Color(0xc5a5ff),
            toolbar: Color(0x302a43),
            tab: Color(0x3c3454),
            status: Color(0x251f36),
            foreground: Color(0xebe4ff),
            background: Color(0x171420),
            chat: Color(0x1e192c),
            message: Color(0x3e3253),
            composer: Color(0x2d253d),
            input: Color(0x171420),
            ..Theme::default()
        },
        ("Ember", false) => Theme {
            accent: Color(0xffaf7b),
            toolbar: Color(0x352821),
            tab: Color(0x49332b),
            status: Color(0x291f1d),
            foreground: Color(0xffe6d2),
            background: Color(0x1c1513),
            chat: Color(0x201916),
            message: Color(0x423129),
            composer: Color(0x31231f),
            input: Color(0x1c1513),
            ..Theme::default()
        },
        _ => Theme::default(),
    }
}

fn slots(t: &mut Theme) -> [(&'static str, &mut Color); UI_COLORS] {
    [
        (tr("Accent"), &mut t.accent),
        (tr("Toolbar"), &mut t.toolbar),
        (tr("Tab"), &mut t.tab),
        (tr("Status"), &mut t.status),
        (tr("Text"), &mut t.foreground),
        (tr("Terminal"), &mut t.background),
        (tr("Chat"), &mut t.chat),
        (tr("Prompt"), &mut t.message),
        (tr("Composer"), &mut t.composer),
        (tr("Input"), &mut t.input),
    ]
}

fn field(label: &str, text: String, cx: &mut Context<Tabs>) -> Entity<Draft> {
    cx.new(|cx| {
        let mut f = Draft::field(label, "", cx);
        f.set_text(text, cx);
        f
    })
}

impl Editor {
    pub(super) fn can_leave(&mut self, cx: &App) -> bool {
        if self.sync(cx).is_ok() && self.options == *cx.global::<Preferences>() {
            return true;
        }
        self.error = Some(tr("Save or cancel your changes before switching panels.").into());
        false
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.acp
            .as_ref()
            .is_some_and(|a| a.fields.iter().any(|f| f.read(cx).composing()))
            || self.font.read(cx).composing()
            || self.hex.read(cx).composing()
            || self
                .languages
                .as_ref()
                .is_some_and(|p| p.input.read(cx).composing())
    }

    fn color(&mut self) -> &mut Color {
        let t = self.options.colors_mut();
        if self.selected < UI_COLORS {
            slots(t)[self.selected].1
        } else {
            &mut t.ansi[self.selected - UI_COLORS]
        }
    }

    fn sync(&mut self, cx: &App) -> anyhow::Result<()> {
        *self.color() = Color::try_from(self.hex.read(cx).text().trim().to_owned())
            .map_err(anyhow::Error::msg)?;
        let family = self.font.read(cx).text().trim();
        let face = self.face.unwrap_or(Face::Terminal);
        let current = face.family(&mut self.options);
        if family != current.as_str() {
            anyhow::ensure!(
                self.families.iter().any(|name| name == family),
                tr("Font not found. Type part of a name and choose an installed font.")
            );
            if face == Face::Terminal {
                let text = cx.text_system();
                let id = text.resolve_font(&gpui::font(family.to_owned()));
                let width = |c| text.advance(id, px(16.), c).ok().map(|size| size.width);
                anyhow::ensure!(
                    width('i').is_some() && width('i') == width('W'),
                    tr("Choose a fixed-width font for the terminal grid.")
                );
            }
            *current = family.to_owned().into();
        }
        self.options.validate()
    }

    fn field(&self, control: Control) -> &Entity<Draft> {
        if control == Control::Hex {
            &self.hex
        } else {
            &self.font
        }
    }

    fn focus_field(&mut self, control: Control, w: &mut Window, cx: &mut Context<Tabs>) {
        self.cursor = Some(control);
        let field = self.field(control);
        w.focus(&field.read(cx).focus.clone(), cx);
        field.update(cx, |f, cx| f.edit(TextEdit::SelectAll, w, cx));
    }

    // Enter the page at its text field, then continue in visual order.
    fn next_control(&self, back: bool) -> (Control, usize) {
        let (order, field) = if self.face.is_some() {
            (FONTS, Control::Font)
        } else {
            (APPEARANCE, Control::Hex)
        };
        let at = |control: Control| order.iter().position(|&(c, _)| c == control);
        let n = order.len();
        order[match self.cursor.and_then(at) {
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
            None => at(field).unwrap(),
        }]
    }

    fn choice(&self, control: Control) -> Option<(usize, usize)> {
        let p = &self.options;
        Some(match control {
            Control::Page => (self.face.is_some().into(), 2),
            Control::Language => (
                Language::ALL.iter().position(|&l| l == p.language).unwrap(),
                Language::ALL.len(),
            ),
            Control::Blur => (p.background_blur.into(), 2),
            Control::Scrollbars => (p.vertical_scrollbars.into(), 2),
            Control::Mode => ((!p.is_light()).into(), 2),
            Control::Face => (
                Face::ALL
                    .iter()
                    .position(|&(face, _)| Some(face) == self.face)?,
                Face::ALL.len(),
            ),
            Control::Width => (p.full_width.into(), 2),
            Control::Cjk => (p.cjk as usize, Cjk::ALL.len()),
            _ => return None,
        })
    }

    fn pick(&mut self, control: Control, i: usize, w: &mut Window, cx: &mut Context<Tabs>) {
        match control {
            Control::Page if self.choice(control).is_some_and(|(at, _)| at != i) => {
                match self.sync(cx) {
                    Ok(()) => self.select_face((i == 1).then_some(Face::Terminal), w, cx),
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            Control::Language => self.options.language = Language::ALL[i],
            Control::Blur => self.options.background_blur = i == 1,
            Control::Scrollbars => self.options.vertical_scrollbars = i == 1,
            Control::Mode => {
                self.change_mode([Appearance::Light, Appearance::Dark][i], cx);
            }
            Control::Face => self.select_face(Some(Face::ALL[i].0), w, cx),
            Control::Width => self.options.full_width = i == 1,
            Control::Cjk => self.options.cjk = Cjk::ALL[i],
            _ => {}
        }
    }

    fn adjust(&mut self, control: Control, up: bool) {
        if let Some((value, range, step)) = control.level(&mut self.options) {
            *value = if up {
                value.saturating_add(step).min(*range.end())
            } else {
                value.saturating_sub(step).max(*range.start())
            };
        }
    }

    fn select_face(&mut self, face: Option<Face>, w: &mut Window, cx: &mut Context<Tabs>) {
        self.picker.close();
        self.spectrum = None;
        self.face = face;
        self.menu = None;
        self.cursor = None;
        let name = face
            .unwrap_or(Face::Terminal)
            .family(&mut self.options)
            .to_string();
        self.font.update(cx, |f, cx| f.set_text(name, cx));
        self.scroll.scroll_to_item(0);
        if face.is_some() {
            self.focus_field(Control::Font, w, cx);
        }
    }

    fn change_mode(&mut self, mode: Appearance, cx: &mut Context<Tabs>) {
        self.options.appearance = mode;
        self.refresh_hex(cx);
    }

    fn refresh_hex(&mut self, cx: &mut Context<Tabs>) {
        self.spectrum = None;
        self.menu = None;
        let text = (*self.color()).into();
        self.hex.update(cx, |f, cx| f.set_text(text, cx));
    }

    fn choose(&mut self, slot: usize, w: &mut Window, cx: &mut Context<Tabs>) {
        self.selected = slot;
        self.scroll.scroll_to_item(0);
        self.refresh_hex(cx);
        self.focus_field(Control::Hex, w, cx);
    }
}

impl Tabs {
    pub(super) fn window_theme(&self, cx: &App) -> Theme {
        match &self.panel {
            Some(Panel::Preferences(p)) => *p.options.colors(),
            _ => *Theme::get(cx),
        }
    }

    pub(super) fn preferences(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let options = cx.global::<Preferences>().clone();
        let font = field(tr("Font name"), options.font_family.to_string(), cx);
        let hex = field(tr("Hex"), options.colors().accent.into(), cx);
        let inputs = [&font, &hex].map(|field| {
            cx.observe(field, |tabs, _, cx| {
                if let Some(Panel::Preferences(p)) = &mut tabs.panel {
                    p.font_edited(cx);
                    p.error = p.sync(cx).err().map(|e| e.to_string());
                    cx.notify();
                }
            })
        });
        let panel = Editor {
            cursor: None,
            face: None,
            spectrum: None,
            picker: fonts::Picker::default(),
            languages: None,
            acp: None,
            menu: None,
            menu_scroll: gpui::ScrollHandle::new(),
            options,
            font,
            hex,
            selected: 0,
            families: cx.text_system().all_font_names(),
            scroll: gpui::ScrollHandle::new(),
            _inputs: inputs,
            error: None,
        };
        self.present(Panel::Preferences(Box::new(panel)), w, cx);
        fonts::load(cx);
    }

    fn edit_preferences(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Editor, &mut Window, &mut Context<Self>),
    ) {
        if let Some(Panel::Preferences(p)) = &mut self.panel
            && !p.composing(cx)
        {
            f(p, w, cx);
            cx.notify();
        }
    }

    pub(super) fn finish_preferences(
        &mut self,
        save: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Preferences(p)) = &mut self.panel else {
            return;
        };
        if p.composing(cx) {
            return;
        }
        if save {
            p.picker.close();
            if let Err(e) = p.sync(cx).and_then(|_| {
                p.options.save().map_err(|e| {
                    anyhow::anyhow!(msg("Check write access to gladterm/ui.json. {}", &[&e]))
                })
            }) {
                p.error = Some(e.to_string());
                cx.notify();
                return;
            }
            let old = cx.global::<Preferences>();
            let resize =
                old.font_size != p.options.font_size || old.font_family != p.options.font_family;
            let reflow = old.cjk != p.options.cjk
                || old.language != p.options.language
                || old.chat_family != p.options.chat_family
                || old.chat_size != p.options.chat_size
                || old.full_width != p.options.full_width
                || old.font_family != p.options.font_family;
            if old.window_background() != p.options.window_background() {
                w.set_background_appearance(p.options.window_background());
            }
            set_language(p.options.language);
            cx.set_global(p.options.clone());
            self.load_window_events("window-config-reloaded", w, cx);
            let metrics = Metrics::configured(cx, None);
            for (_, client) in &self.pages {
                client.update(cx, |page, cx| {
                    if resize {
                        page.grid.metrics = metrics;
                    }
                    if reflow {
                        page.conversation.remeasure();
                    }
                    page.conversation.editor.update(cx, |_, cx| cx.notify());
                    cx.notify();
                });
            }
        }
        self.show(w, cx);
    }

    fn pick_preference(
        &mut self,
        control: Control,
        i: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if control == Control::Page
            && let Some(Panel::Preferences(p)) = &mut self.panel
        {
            // Leave the field before its page goes away.
            p.cursor = None;
            w.focus(&self.panel_focus, cx);
        }
        self.edit_preferences(w, cx, |p, w, cx| p.pick(control, i, w, cx));
    }

    fn focus_preference(
        &mut self,
        (control, section): (Control, usize),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Preferences(p)) = &mut self.panel else {
            return;
        };
        p.picker.close();
        p.scroll.scroll_to_item(section);
        if matches!(control, Control::Hex | Control::Font) {
            p.focus_field(control, w, cx);
        } else {
            p.cursor = Some(control);
            w.focus(&self.panel_focus, cx);
        }
        cx.notify();
    }

    fn activate_preference(&mut self, control: Control, w: &mut Window, cx: &mut Context<Self>) {
        match control {
            Control::Close | Control::Cancel => self.finish_preferences(false, w, cx),
            Control::Save => self.finish_preferences(true, w, cx),
            Control::Language => self.open_languages(w, cx),
            Control::Scheme => self.open_color_menu(Menu::Scheme, w, cx),
            Control::Target => self.open_color_menu(Menu::Color, w, cx),
            Control::Spectrum => self.open_spectrum(w, cx),
            Control::FontList => self.edit_preferences(w, cx, Editor::toggle_fonts),
            Control::Reset => self.edit_preferences(w, cx, |p, w, cx| {
                p.options = Preferences::default();
                p.select_face(None, w, cx);
                p.choose(0, w, cx);
            }),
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
        let Some(Panel::Preferences(p)) = &mut self.panel else {
            return false;
        };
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
            w.focus(&self.panel_focus, cx);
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

    fn open_color_menu(&mut self, menu: Menu, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.panel_focus, cx);
        self.edit_preferences(w, cx, |p, _, _| {
            p.spectrum = None;
            p.cursor = Some(menu.control());
            let i = menu.current(p).unwrap_or(0);
            p.scroll.scroll_to_item(0);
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
        let Some(Panel::Preferences(p)) = &mut self.panel else {
            return;
        };
        if !w.is_window_active() || e.prefer_character_input || p.composing(cx) {
            return;
        }
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if p.acp.is_some() {
            if self.acp_key(key, mods, w, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if mods.control && key == "3" {
            self.acp_form(None, w, cx);
            cx.stop_propagation();
            return;
        }
        // A press can move focus to a field or open a menu. Its repeats must not
        // pick from the menu or save.
        let typing = p.languages.is_some()
            || matches!(p.cursor, Some(Control::Hex | Control::Font)) && p.menu.is_none();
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
            .filter(|c| !matches!(c, Control::Hex | Control::Font))
            .filter(|_| p.menu.is_none() && mods == Modifiers::default());
        if let Some(control) = control
            && self.control_key(control, key, w, cx)
        {
            cx.stop_propagation();
            return;
        }
        let Some(Panel::Preferences(p)) = &mut self.panel else {
            return;
        };
        if let Some((menu, at)) = p.menu {
            let last = menu.len() - 1;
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
        } else if mods == Modifiers::alt()
            && let [n @ b'1'..=b'5'] = key.as_bytes()
        {
            let index = usize::from(n - b'1');
            if p.face.is_some() {
                self.edit_preferences(w, cx, |p, w, cx| {
                    p.select_face(Some(Face::ALL[index].0), w, cx)
                });
            } else if index == 4 {
                p.options.background_blur = !p.options.background_blur;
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
            } else if let Some(&menu) = [Menu::Scheme, Menu::Color].get(index) {
                self.open_color_menu(menu, w, cx);
            }
        } else if key == "s" && mods == Modifiers::secondary_key(cx) {
            self.finish_preferences(true, w, cx);
        } else if key == "tab" && mods == Modifiers::control() {
            let page = usize::from(p.face.is_none());
            self.pick_preference(Control::Page, page, w, cx);
        } else if key == "tab" && (mods == Modifiers::default() || mods == Modifiers::shift()) {
            let next = p.next_control(mods.shift);
            self.focus_preference(next, w, cx);
        } else if mods == Modifiers::default() {
            match key {
                "escape" => self.finish_preferences(false, w, cx),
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

fn button(ui: UiColors, label: &'static str) -> Stateful<Div> {
    div()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .px_3()
        .py_1()
        .rounded_md()
        .flex_none()
        .text_size(px(14.))
        .bg(rgb(ui.control))
        .hover(|s| s.bg(rgb(ui.hover)))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .child(label)
}

fn row() -> Div {
    div().flex().flex_none().items_center().gap_2()
}

fn choice(ui: UiColors, label: &'static str, selected: bool) -> Stateful<Div> {
    button(ui, label)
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

fn label(ui: UiColors, text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .text_color(rgb(ui.muted))
        .child(text.into())
}

impl Editor {
    fn mark(&self, control: Control, el: Stateful<Div>) -> Stateful<Div> {
        el.when(self.cursor == Some(control), |s| {
            s.relative()
                .when(self.menu.is_none(), |s| s.aria_active_descendant())
                .child(focus_ring(self.options.colors().ui()))
        })
    }

    fn text_field(&self, control: Control, cx: &Context<Tabs>) -> Div {
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .on_any_mouse_down(cx.listener(move |tabs, _, _, cx| {
                if let Some(Panel::Preferences(p)) = &mut tabs.panel {
                    p.cursor = Some(control);
                    cx.notify();
                }
            }))
            .child(self.field(control).clone())
            .when(self.cursor == Some(control), |s| {
                s.child(focus_ring(self.options.colors().ui()))
            })
    }

    fn command(&self, control: Control, el: Stateful<Div>, cx: &Context<Tabs>) -> Stateful<Div> {
        let activate =
            cx.listener(move |tabs: &mut Tabs, _, w, cx| tabs.activate_preference(control, w, cx));
        self.mark(control, el.on_click(activate))
    }

    fn choices(
        &self,
        control: Control,
        names: impl IntoIterator<Item = &'static str>,
        cx: &Context<Tabs>,
    ) -> Vec<Stateful<Div>> {
        let ui = self.options.colors().ui();
        let current = self.choice(control).map(|(at, _)| at);
        names
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                let on = current == Some(i);
                let el = choice(ui, name, on).on_click(
                    cx.listener(move |tabs, _, w, cx| tabs.pick_preference(control, i, w, cx)),
                );
                let el = if control == Control::Page {
                    el.role(Role::Tab).aria_selected(on)
                } else {
                    el.aria_label(format!("{} · {name}", tr(control.name())))
                        .aria_toggled(on.into())
                };
                if on { self.mark(control, el) } else { el }
            })
            .collect()
    }

    fn ansi_samples(&self, cx: &Context<Tabs>) -> Div {
        let colors = self.options.colors().ansi;
        div()
            .flex()
            .gap(px(2.))
            .children(colors.into_iter().enumerate().map(|(i, color)| {
                let slot = UI_COLORS + i;
                div()
                    .id(("ansi", i))
                    .role(Role::Button)
                    .aria_label(format!("ANSI {i}  ·  #{:06x}", color.0))
                    .aria_selected(self.selected == slot)
                    .flex_1()
                    .h(px(16.))
                    .rounded_sm()
                    .bg(rgb(color.0))
                    .border_1()
                    .border_color(rgb(color.mix(Color(0xffffff), 15).0))
                    .when(self.selected == slot, |s| {
                        s.border_2().border_color(rgb(color.ink(0xffffff)))
                    })
                    .hover(|s| s.border_2().border_color(rgb(color.ink(0xffffff))))
                    .cursor_pointer()
                    .tooltip(tip(format!("ANSI {i}  ·  #{:06x}", color.0)))
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, w, cx| p.choose(slot, w, cx))
                    }))
            }))
    }

    fn preview(&self, cx: &Context<Tabs>) -> Div {
        let ui = self.options.colors().ui();
        let t = *self.options.colors();
        let tab = |text, bg: Color| {
            div()
                .px_3()
                .py_1()
                .rounded_t_md()
                .bg(rgb(bg.0))
                .text_color(rgb(bg.ink(0xd9e2ef)))
                .child(text)
        };
        let font = self.options.font_size as f32;
        let terminal = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .px_3()
            .py_2()
            .font_family(self.options.font_family.clone())
            .text_size(px(font))
            .line_height(px(font * 1.25))
            .text_color(rgb(t.foreground.0))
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
                    .text_color(rgb(t.ansi[2].0))
                    .child("test result: ok"),
            )
            .when(self.face.is_none(), |s| {
                s.child(self.ansi_samples(cx).mt_2())
            });
        let chat_font = f32::from(self.options.chat_size);
        let chat = div()
            .font_family(self.options.chat_family.clone())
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
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .truncate()
                    .bg(rgb(t.message.0))
                    .text_color(rgb(t.message.ink(0xe4efff)))
                    .child(tr("Review changes")),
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
                                .font_family(self.options.composer_family.clone())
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
            );
        div()
            .flex_none()
            .font_family(self.options.ui_family.clone())
            .text_size(px(f32::from(self.options.ui_size) - 2.))
            .rounded_lg()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(ui.border))
            .bg(rgb(t.background.0))
            .child(
                row()
                    .pt_2()
                    .px_2()
                    .bg(rgb(t.toolbar.0))
                    .child(tab(tr("Terminal"), t.background))
                    .child(tab(tr("Chat"), t.tab)),
            )
            .child(div().flex().child(terminal).child(chat))
            .child(
                row()
                    .px_3()
                    .bg(rgb(t.status.0))
                    .text_color(rgb(t.status.ink(0xa6b8cf)))
                    .font_family(self.options.status_family.clone())
                    .text_size(px(f32::from(self.options.status_size)))
                    .line_height(px(f32::from(self.options.status_size) + 9.))
                    .child(div().flex_none().child(tr("Live preview")))
                    .child(div().flex_1().min_w_0().truncate().text_right().child(msg(
                        "Terminal {} px    ·    Chat {} px",
                        &[&self.options.font_size, &self.options.chat_size],
                    ))),
            )
    }

    fn stepper(&self, control: Control, cx: &Context<Tabs>) -> Div {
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
                .id((control.name(), usize::from(up)))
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
                        s.opacity(0.45)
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
            .id(control.name())
            .role(Role::SpinButton)
            .aria_label(format!("{name} · {text}"))
            .my_2()
            .child(step(false))
            .child(div().w(px(width)).text_center().child(text))
            .child(step(true));
        div()
            .flex_none()
            .ml_2()
            .child(label(ui, name))
            .child(self.mark(control, group))
    }

    fn apply_item(&mut self, menu: Menu, index: usize, w: &mut Window, cx: &mut Context<Tabs>) {
        self.menu = None;
        match menu {
            Menu::Scheme => {
                *self.options.colors_mut() = preset(SCHEMES[index], self.options.is_light());
                self.choose(self.selected, w, cx);
            }
            Menu::Color => self.choose(index, w, cx),
        }
    }

    fn dropdown(&self, menu: Menu, cx: &Context<Tabs>) -> Div {
        let ui = self.options.colors().ui();
        let mut t = *self.options.colors();
        let current = menu.current(self);
        let (label_text, shortcut) = match menu {
            Menu::Scheme => ("Color scheme", "Alt+1"),
            Menu::Color => ("Color target", "Alt+2"),
        };
        let item = |name: String, color: Color| {
            row()
                .child(
                    div()
                        .size(px(15.))
                        .rounded_sm()
                        .border_1()
                        .border_color(rgb(ui.border))
                        .bg(rgb(color.0)),
                )
                .child(div().flex_1().min_w_0().truncate().child(name))
        };
        let mut option = |i: usize| -> (String, Color) {
            match menu {
                Menu::Scheme => {
                    let t = preset(SCHEMES[i], self.options.is_light());
                    match (SCHEMES[i], self.options.is_light()) {
                        ("Classic", true) => (tr("Classic White").to_owned(), t.background),
                        ("Classic", false) => (tr("Classic Black").to_owned(), t.background),
                        (name, _) => (tr(name).to_owned(), t.accent),
                    }
                }
                Menu::Color if i < UI_COLORS => {
                    let (name, color) = &slots(&mut t)[i];
                    (name.to_string(), **color)
                }
                Menu::Color => (format!("ANSI {}", i - UI_COLORS), t.ansi[i - UI_COLORS]),
            }
        };
        let (name, color) = match current {
            Some(i) => option(i),
            None => (tr("Custom").to_owned(), self.options.colors().accent),
        };
        let open = self.menu.is_some_and(|(m, _)| m == menu);
        let trigger = row()
            .id(label_text)
            .role(Role::Button)
            .aria_label(format!("{} · {name}", tr(label_text)))
            .aria_expanded(open)
            .mt_1()
            .h(px(46.))
            .px_3()
            .cursor_pointer()
            .bg(rgb(ui.control))
            .border_1()
            .border_color(rgb(ui.border))
            .when(open, |s| s.border_color(rgb(ui.accent)))
            .rounded_md()
            .hover(|s| s.bg(rgb(ui.hover)).border_color(rgb(ui.accent)))
            .tooltip(tip(shortcut))
            .child(item(name, color).flex_1().min_w_0())
            .child(crate::icon!("chevron-down", 15.).text_color(rgb(ui.muted)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        let mut field = div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(label(ui, tr(label_text)).truncate())
            .child(self.command(menu.control(), trigger, cx));
        if let Some((open, at)) = self.menu
            && menu == open
        {
            let mut list = div()
                .id("color-list")
                .role(Role::ListBox)
                .aria_label(tr(label_text))
                .occlude()
                .w(px(208.))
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
            for i in 0..menu.len() {
                let (name, color) = option(i);
                list = list.child(
                    item(name.clone(), color)
                        .id(("color-option", i))
                        .role(Role::ListBoxOption)
                        .aria_label(name)
                        .aria_selected(current == Some(i))
                        .when(at == i, |d| d.aria_active_descendant())
                        .px_2()
                        .h(px(32.))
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

    fn scroll_page(&self) -> Stateful<Div> {
        div()
            .id("settings-scroll")
            .track_scroll(&self.scroll)
            .min_h_0()
            .overflow_y_scroll()
    }

    fn appearance(&self, cx: &Context<Tabs>) -> Stateful<Div> {
        let ui = self.options.colors().ui();
        self.scroll_page()
            .child(
                row()
                    .child(self.dropdown(Menu::Scheme, cx))
                    .child(self.dropdown(Menu::Color, cx))
                    .child(self.color_field(cx)),
            )
            .child(div().mt_4().child(self.preview(cx)))
            .child(divider(ui).my_4())
            .child(self.language_choices(cx))
            .child(
                row()
                    .flex_wrap()
                    .mt_3()
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Terminal")),
                    )
                    .child(
                        div()
                            .flex_none()
                            .child(label(ui, tr("Background blur")))
                            .child(
                                row().my_2().children(
                                    self.choices(Control::Blur, ["Off", "On"].map(tr), cx)
                                        .into_iter()
                                        .map(|s| s.tooltip(tip("Alt+5"))),
                                ),
                            ),
                    )
                    .child(self.stepper(Control::Opacity, cx))
                    .child(self.stepper(Control::WheelLines, cx)),
            )
            .child(
                row()
                    .mt_3()
                    .flex_wrap()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Color mode")),
                    )
                    .children(
                        self.choices(Control::Mode, ["Light", "Dark"].map(tr), cx)
                            .into_iter()
                            .map(|s| s.tooltip(tip("Alt+4"))),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Vertical scrollbars")),
                    )
                    .children(self.choices(Control::Scrollbars, ["Off", "On"].map(tr), cx)),
            )
    }

    fn fonts_page(&self, cx: &Context<Tabs>) -> Stateful<Div> {
        let ui = self.options.colors().ui();
        let roles = self
            .choices(Control::Face, Face::ALL.map(|(_, name)| tr(name)), cx)
            .into_iter()
            .enumerate()
            .map(|(i, s)| s.px_2().tooltip(tip(format!("Alt+{}", i + 1))));
        let sizes = [
            Control::TerminalSize,
            Control::InterfaceSize,
            Control::ChatSize,
            Control::InputSize,
            Control::StatusSize,
        ]
        .map(|control| self.stepper(control, cx));
        let widths = ["Reading width", "Full width"].map(tr);
        self.scroll_page()
            .child(row().flex_wrap().gap_1().children(roles))
            .child(self.font_dropdown(cx))
            .child(divider(ui).my_3())
            .child(row().flex_wrap().justify_between().children(sizes))
            .child(
                row()
                    .mt_3()
                    .child(div().flex_1().child(tr("Chat width")))
                    .children(self.choices(Control::Width, widths, cx)),
            )
            .child(
                row()
                    .mt_2()
                    .flex_wrap()
                    .gap_1()
                    .child(div().flex_1().child("CJK"))
                    .children(self.choices(Control::Cjk, Cjk::ALL.map(Cjk::label), cx))
                    .child(
                        div()
                            .ml_2()
                            .font(self.options.face(crate::UI_FONT.into()))
                            .text_size(px(18.))
                            .child("门骨直令海漢"),
                    ),
            )
            .child(
                div()
                    .mt_3()
                    .font(self.options.face(self.options.ui_family.clone()))
                    .child(self.preview(cx)),
            )
    }

    pub(super) fn render(&self, card: Div, cx: &Context<Tabs>) -> Div {
        let ui = self.options.colors().ui();
        if let Some(form) = &self.acp {
            return form.render(card, ui, cx);
        }
        let body = if self.face.is_some() {
            self.fonts_page(cx)
        } else {
            self.appearance(cx)
        };
        let header = row()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(21.))
                    .child(tr("Settings")),
            )
            .child(
                row()
                    .id("settings-pages")
                    .role(Role::TabList)
                    .aria_label(tr("Settings"))
                    .p_1()
                    .gap_1()
                    .rounded_lg()
                    .bg(rgb(ui.field))
                    .children(
                        self.choices(Control::Page, ["Appearance", "Fonts & layout"].map(tr), cx)
                            .into_iter()
                            .enumerate()
                            .map(|(i, s)| {
                                s.tooltip(tip("Ctrl+Tab"))
                                    .when(self.face.is_some() != (i == 1), |s| s.bg(rgb(ui.field)))
                            }),
                    ),
            )
            .child(
                button(ui, "ACP")
                    .tooltip(tip("ACP    Ctrl+3"))
                    .on_click(cx.listener(|t, _, w, cx| t.acp_form(None, w, cx))),
            )
            .child(self.mark(Control::Close, Tabs::panel_close(cx)));
        let error = self.error.as_ref().filter(|_| !self.picker.suggesting());
        let status = error.cloned().unwrap_or_else(|| {
            if self.face.is_none() && self.options.background_blur {
                if self.options.background_opacity == 100 {
                    tr("Lower background opacity below 100% to see blur.")
                } else {
                    tr("Desktops without blur support show transparency only.")
                }
            } else {
                tr("Applies to this window and new windows.")
            }
            .to_owned()
        });
        let reset = button(ui, tr("Reset")).tooltip(tip(tr(
            "Restore default settings, including the system language",
        )));
        let save = button(ui, tr("Save"))
            .tooltip(tip("Ctrl+S"))
            .bg(rgb(ui.accent))
            .text_color(rgb(ui.on_accent))
            .hover(|s| s.bg(rgb(ui.accent_hover)));
        let actions = row()
            .child(self.command(Control::Reset, reset, cx))
            .child(
                label(ui, status.clone())
                    .id("settings-status")
                    .role(Role::Status)
                    .aria_label(status)
                    .flex_1()
                    .min_w_0()
                    .when(error.is_some(), |s| s.text_color(rgb(ui.error))),
            )
            .child(self.command(
                Control::Cancel,
                button(ui, tr("Cancel")).tooltip(tip("Esc")),
                cx,
            ))
            .child(self.command(Control::Save, save, cx));
        card.max_w(px(750.))
            .h(px(586.))
            .capture_any_mouse_down(cx.listener(|tabs, _, _, cx| {
                if let Some(Panel::Preferences(p)) = &mut tabs.panel
                    && p.cursor.take().is_some()
                {
                    cx.notify();
                }
            }))
            .child(header)
            .child(body.flex_1())
            .children(crate::scrollbar::vertical(&self.scroll, cx))
            .child(actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steppers_accept_exactly_the_saved_ranges() {
        for &(control, _) in APPEARANCE.iter().chain(FONTS) {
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
