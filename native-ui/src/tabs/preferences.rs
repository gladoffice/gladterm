//! Editing is local to this panel. Saving applies one complete snapshot to
//! the window. Preview never resizes a PTY or mutates a live adapter frame.
mod colors;
mod fonts;

use super::{Panel, Tabs, toolbar::tip};
use crate::{
    grid::Metrics,
    i18n::{Language, msg, set_language, tr},
    reader::{Draft, TextEdit},
    theme::{Appearance, Color, Preferences, Theme, UiColors},
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, MouseButton, Stateful,
    Subscription, Window, div, prelude::*, px, rgb,
};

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

enum Scale {
    Units(std::ops::RangeInclusive<u8>),
    Opacity,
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
    menu: Option<(Menu, usize)>,
    spectrum: Option<colors::Spectrum>,
    picker: fonts::Picker,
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

fn field(text: String, cx: &mut Context<Tabs>) -> Entity<Draft> {
    cx.new(|cx| {
        let mut f = Draft::new(cx);
        f.composer = Some(gladterm_plugin::Composer {
            rows: 1,
            monospace: false,
            side: false,
            label: String::new(),
            placeholder: String::new(),
        });
        f.set_text(text, cx);
        f
    })
}

fn select_all(field: &Entity<Draft>, w: &mut Window, cx: &mut Context<Tabs>) {
    w.focus(&field.read(cx).focus.clone(), cx);
    field.update(cx, |f, cx| f.edit(TextEdit::SelectAll, w, cx));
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
        self.font.read(cx).composing() || self.hex.read(cx).composing()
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

    fn select_face(&mut self, face: Option<Face>, w: &mut Window, cx: &mut Context<Tabs>) {
        self.picker.close();
        self.spectrum = None;
        self.face = face;
        self.menu = None;
        let name = face
            .unwrap_or(Face::Terminal)
            .family(&mut self.options)
            .to_string();
        self.font.update(cx, |f, cx| f.set_text(name, cx));
        self.scroll.scroll_to_item(0);
        if face.is_some() {
            select_all(&self.font, w, cx);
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
        select_all(&self.hex, w, cx);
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
        let font = field(options.font_family.to_string(), cx);
        let hex = field(options.colors().accent.into(), cx);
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
            face: None,
            spectrum: None,
            picker: fonts::Picker::default(),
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
            let reflow = old.chat_family != p.options.chat_family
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
                        page.reader.remeasure();
                    }
                    page.reader.editor.update(cx, |_, cx| cx.notify());
                    cx.notify();
                });
            }
        }
        self.show(w, cx);
    }

    fn switch_preferences(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.panel_focus, cx);
        self.edit_preferences(w, cx, |p, w, cx| {
            if let Err(e) = p.sync(cx) {
                p.error = Some(e.to_string());
                return;
            }
            p.select_face(p.face.is_none().then_some(Face::Terminal), w, cx);
        })
    }

    fn open_color_menu(&mut self, menu: Menu, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.panel_focus, cx);
        self.edit_preferences(w, cx, |p, _, _| {
            p.spectrum = None;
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
        if p.font_key(key, mods, w, cx) || p.spectrum_key(key, mods, cx) {
            cx.stop_propagation();
            return;
        }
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
            self.switch_preferences(w, cx);
        } else if key == "tab" && (mods == Modifiers::default() || mods == Modifiers::shift()) {
            p.scroll.scroll_to_item(0);
            select_all(if p.face.is_some() { &p.font } else { &p.hex }, w, cx);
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
        .bg(rgb(ui.control))
        .text_color(rgb(ui.muted))
        .when(selected, |s| {
            s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
        })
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
    fn ansi_samples(&self, cx: &Context<Tabs>) -> Div {
        let colors = self.options.colors().ansi;
        div()
            .flex()
            .gap(px(2.))
            .children(colors.into_iter().enumerate().map(|(i, color)| {
                let slot = UI_COLORS + i;
                div()
                    .id(("ansi", i))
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

    fn stepper(
        &self,
        name: &'static str,
        value: u8,
        scale: Scale,
        set: fn(&mut Preferences, u8),
        cx: &Context<Tabs>,
    ) -> Div {
        let ui = self.options.colors().ui();
        let (range, increment, display) = match scale {
            Scale::Units(range) => (range, 1, div().w(px(21.)).child(value.to_string())),
            Scale::Opacity => (
                Preferences::BACKGROUND_OPACITY,
                5,
                div().w(px(60.)).child(format!("{value}%")),
            ),
        };
        let step = |delta: i8| {
            let next = value
                .saturating_add_signed(delta)
                .clamp(*range.start(), *range.end());
            div()
                .id((name, usize::from(delta > 0)))
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .bg(rgb(ui.control))
                .child(if delta > 0 {
                    crate::icon!("plus", 16.)
                } else {
                    crate::icon!("minus", 16.)
                })
                .map(|s| {
                    if next != value {
                        s.cursor_pointer()
                            .hover(|s| s.bg(rgb(ui.hover)))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                tabs.edit_preferences(w, cx, |p, _, _| set(&mut p.options, next))
                            }))
                    } else {
                        s.opacity(0.45)
                    }
                })
        };
        div().flex_none().ml_2().child(label(ui, tr(name))).child(
            row()
                .my_2()
                .child(step(-increment))
                .child(display.text_center())
                .child(step(increment)),
        )
    }

    fn language_choices(&self, cx: &Context<Tabs>) -> Div {
        let ui = self.options.colors().ui();
        row()
            .flex_wrap()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("Language")),
            )
            .children(Language::ALL.into_iter().map(|language| {
                choice(ui, language.name(), false)
                    .px_2()
                    .when(self.options.language == language, |s| {
                        s.bg(rgb(ui.accent))
                            .text_color(rgb(ui.on_accent))
                            .hover(|s| s.bg(rgb(ui.accent_hover)))
                    })
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, _, _| p.options.language = language)
                    }))
            }))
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
        let mut option = |i: usize| match menu {
            Menu::Scheme if SCHEMES[i] == "Classic" => item(
                tr(if self.options.is_light() {
                    "Classic White"
                } else {
                    "Classic Black"
                })
                .to_owned(),
                preset(SCHEMES[i], self.options.is_light()).background,
            ),
            Menu::Scheme => item(
                tr(SCHEMES[i]).to_owned(),
                preset(SCHEMES[i], self.options.is_light()).accent,
            ),
            Menu::Color if i < UI_COLORS => {
                let (name, color) = &slots(&mut t)[i];
                item(name.to_string(), **color)
            }
            Menu::Color => item(format!("ANSI {}", i - UI_COLORS), t.ansi[i - UI_COLORS]),
        };
        let selected = match current {
            Some(i) => option(i),
            None => item(tr("Custom").to_owned(), self.options.colors().accent),
        };
        let mut field = div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(label(ui, tr(label_text)).truncate())
            .child(
                row()
                    .id(label_text)
                    .mt_1()
                    .h(px(46.))
                    .px_3()
                    .cursor_pointer()
                    .bg(rgb(ui.control))
                    .border_1()
                    .border_color(rgb(ui.border))
                    .when(self.menu.is_some_and(|(m, _)| m == menu), |s| {
                        s.border_color(rgb(ui.accent))
                    })
                    .rounded_md()
                    .hover(|s| s.bg(rgb(ui.hover)).border_color(rgb(ui.accent)))
                    .tooltip(tip(shortcut))
                    .child(selected.flex_1().min_w_0())
                    .child(crate::icon!("chevron-down", 15.).text_color(rgb(ui.muted)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, w, cx| tabs.open_color_menu(menu, w, cx))),
            );
        if let Some((open, at)) = self.menu
            && menu == open
        {
            let mut list = div()
                .id("color-list")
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
                list = list.child(
                    option(i)
                        .id(("color-option", i))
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
                            .child(list),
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
                            .child(row().my_2().children([(false, "Off"), (true, "On")].map(
                                |(enabled, name)| {
                                    let selected = self.options.background_blur == enabled;
                                    choice(ui, tr(name), selected)
                                        .role(gpui::Role::Button)
                                        .aria_label(format!(
                                            "{} · {}",
                                            tr("Background blur"),
                                            tr(name)
                                        ))
                                        .aria_selected(selected)
                                        .tooltip(tip("Alt+5"))
                                        .on_click(cx.listener(move |tabs, _, w, cx| {
                                            tabs.edit_preferences(w, cx, |p, _, _| {
                                                p.options.background_blur = enabled;
                                            })
                                        }))
                                },
                            ))),
                    )
                    .child(self.stepper(
                        "Background opacity",
                        self.options.background_opacity,
                        Scale::Opacity,
                        |p, n| p.background_opacity = n,
                        cx,
                    ))
                    .child(self.stepper(
                        "Wheel lines",
                        self.options.wheel_lines,
                        Scale::Units(1..=20),
                        |p, n| p.wheel_lines = n,
                        cx,
                    )),
            )
            .child(
                row()
                    .mt_3()
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Color mode")),
                    )
                    .children(
                        [(Appearance::Light, "Light"), (Appearance::Dark, "Dark")].map(
                            |(mode, name)| {
                                choice(ui, tr(name), self.options.appearance == mode)
                                    .tooltip(tip("Alt+4"))
                                    .on_click(cx.listener(move |tabs, _, w, cx| {
                                        tabs.edit_preferences(w, cx, |p, _, cx| {
                                            p.change_mode(mode, cx)
                                        })
                                    }))
                            },
                        ),
                    ),
            )
    }

    fn fonts_page(&self, selected: Face, cx: &Context<Tabs>) -> Stateful<Div> {
        let ui = self.options.colors().ui();
        let p = &self.options;
        let mut choices = row().flex_wrap().gap_1();
        for (i, (face, name)) in Face::ALL.into_iter().enumerate() {
            choices = choices.child(
                choice(ui, tr(name), selected == face)
                    .px_2()
                    .tooltip(tip(format!("Alt+{}", i + 1)))
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, w, cx| p.select_face(Some(face), w, cx))
                    })),
            );
        }
        let sizes = row()
            .flex_wrap()
            .justify_between()
            .child(self.stepper(
                "Terminal px",
                p.font_size,
                Scale::Units(10..=32),
                |p, n| p.font_size = n,
                cx,
            ))
            .child(self.stepper(
                "Interface px",
                p.ui_size,
                Scale::Units(13..=17),
                |p, n| p.ui_size = n,
                cx,
            ))
            .child(self.stepper(
                "Chat px",
                p.chat_size,
                Scale::Units(12..=24),
                |p, n| p.chat_size = n,
                cx,
            ))
            .child(self.stepper(
                "Input px",
                p.composer_size,
                Scale::Units(12..=24),
                |p, n| p.composer_size = n,
                cx,
            ))
            .child(self.stepper(
                "Status px",
                p.status_size,
                Scale::Units(10..=20),
                |p, n| p.status_size = n,
                cx,
            ));
        let mut width = row().mt_3().child(div().flex_1().child(tr("Chat width")));
        for (full, name) in [(false, "Reading width"), (true, "Full width")] {
            width = width.child(
                choice(ui, tr(name), p.full_width == full).on_click(cx.listener(
                    move |tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, _, _| p.options.full_width = full)
                    },
                )),
            );
        }
        self.scroll_page()
            .child(choices)
            .child(self.font_dropdown(cx))
            .child(divider(ui).my_3())
            .child(sizes)
            .child(width)
            .child(div().mt_4().child(self.preview(cx)))
    }

    pub(super) fn render(&self, card: Div, cx: &Context<Tabs>) -> Div {
        let ui = self.options.colors().ui();
        let body = match self.face {
            Some(face) => self.fonts_page(face, cx),
            None => self.appearance(cx),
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
            .child(row().p_1().gap_1().rounded_lg().bg(rgb(ui.field)).children(
                [("Appearance", false), ("Fonts & layout", true)].map(|(name, fonts)| {
                    choice(ui, tr(name), self.face.is_some() == fonts)
                        .tooltip(tip("Ctrl+Tab"))
                        .when(self.face.is_some() != fonts, |s| {
                            s.bg(rgb(ui.field)).text_color(rgb(ui.muted)).on_click(
                                cx.listener(|tabs, _, w, cx| tabs.switch_preferences(w, cx)),
                            )
                        })
                }),
            ))
            .child(Tabs::panel_close(cx));
        let error = self.error.as_ref().filter(|_| !self.picker.suggesting());
        let actions = row()
            .child(
                button(ui, tr("Reset"))
                    .tooltip(tip(tr(
                        "Restore default settings, including the system language",
                    )))
                    .on_click(cx.listener(|tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, w, cx| {
                            p.options = Preferences::default();
                            p.select_face(None, w, cx);
                            p.choose(0, w, cx);
                        })
                    })),
            )
            .child(
                label(
                    ui,
                    error.cloned().unwrap_or_else(|| {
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
                    }),
                )
                .flex_1()
                .min_w_0()
                .when(error.is_some(), |s| s.text_color(rgb(ui.error))),
            )
            .child(
                button(ui, tr("Cancel"))
                    .tooltip(tip("Esc"))
                    .on_click(cx.listener(|tabs, _, w, cx| tabs.finish_preferences(false, w, cx))),
            )
            .child(
                button(ui, tr("Save"))
                    .tooltip(tip("Ctrl+S"))
                    .bg(rgb(ui.accent))
                    .text_color(rgb(ui.on_accent))
                    .hover(|s| s.bg(rgb(ui.accent_hover)))
                    .on_click(cx.listener(|tabs, _, w, cx| tabs.finish_preferences(true, w, cx))),
            );
        card.max_w(px(750.))
            .h(px(586.))
            .child(header)
            .child(body.flex_1())
            .child(actions)
    }
}
