//! Editing is local to this panel. Saving applies one complete snapshot to
//! the window. Preview never resizes a PTY or mutates a live adapter frame.
use super::{Panel, Tabs, toolbar::tip};
use crate::{
    grid::Metrics,
    i18n::{Language, msg, set_language, tr},
    reader::{Draft, TextEdit},
    theme::{Color, Preferences, Theme},
};
use gpui::{
    App, Context, Div, Entity, FontWeight, KeyDownEvent, Modifiers, MouseButton, Stateful,
    Subscription, Window, div, prelude::*, px, rgb,
};

pub(super) struct Editor {
    options: Preferences,
    font: Entity<Draft>,
    hex: Entity<Draft>,
    selected: usize,
    families: Vec<String>,
    scroll: gpui::ScrollHandle,
    _inputs: [Subscription; 2],
    error: Option<String>,
}

fn preset(name: &str) -> Theme {
    match name {
        "Orchid" => Theme {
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
        "Ember" => Theme {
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

fn slots(t: &mut Theme) -> [(&'static str, &mut Color); 10] {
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
    fn composing(&self, cx: &App) -> bool {
        self.font.read(cx).composing() || self.hex.read(cx).composing()
    }

    fn color(&mut self) -> &mut Color {
        let t = &mut self.options.theme;
        if self.selected < 10 {
            slots(t)[self.selected].1
        } else {
            &mut t.ansi[self.selected - 10]
        }
    }

    fn sync(&mut self, cx: &App) -> anyhow::Result<()> {
        *self.color() = Color::try_from(self.hex.read(cx).text().trim().to_owned())
            .map_err(anyhow::Error::msg)?;
        let family = self.font.read(cx).text().trim();
        if family != self.options.font_family.as_str() {
            anyhow::ensure!(
                self.families.iter().any(|name| name == family),
                tr("Font not found. Type part of a name and choose an installed font.")
            );
            let text = cx.text_system();
            let id = text.resolve_font(&gpui::font(family.to_owned()));
            let width = |c| text.advance(id, px(16.), c).ok().map(|size| size.width);
            anyhow::ensure!(
                width('i').is_some() && width('i') == width('W'),
                tr("Choose a fixed-width font for the terminal grid.")
            );
            self.options.font_family = family.to_owned().into();
        }
        self.options.validate()
    }

    fn choose(&mut self, slot: usize, w: &mut Window, cx: &mut Context<Tabs>) {
        self.selected = slot;
        let text = (*self.color()).into();
        self.hex.update(cx, |f, cx| f.set_text(text, cx));
        select_all(&self.hex, w, cx);
    }
}

impl Tabs {
    pub(super) fn preferences(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let options = cx.global::<Preferences>().clone();
        let font = field(options.font_family.to_string(), cx);
        let hex = field(options.theme.accent.into(), cx);
        let inputs = [&font, &hex].map(|field| {
            cx.observe(field, |tabs, _, cx| {
                if let Some(Panel::Preferences(p)) = &mut tabs.panel {
                    p.error = p.sync(cx).err().map(|e| e.to_string());
                    cx.notify();
                }
            })
        });
        let panel = Editor {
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

    fn finish_preferences(&mut self, save: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Panel::Preferences(p)) = &mut self.panel else {
            return;
        };
        if p.composing(cx) {
            return;
        }
        if save {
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
            set_language(p.options.language);
            cx.set_global(p.options.clone());
            let metrics = Metrics::configured(cx, None);
            for (_, client) in &self.pages {
                client.update(cx, |page, cx| {
                    if resize {
                        page.grid.metrics = metrics;
                    }
                    page.reader.editor.update(cx, |_, cx| cx.notify());
                    cx.notify();
                });
            }
        }
        if self.pages.is_empty() {
            self.browse(w, cx);
        } else {
            self.show(w, cx);
        }
    }

    pub(super) fn preference_key(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Panel::Preferences(p)) = &self.panel else {
            return;
        };
        if !w.is_window_active() || e.prefer_character_input || p.composing(cx) {
            return;
        }
        let key = e.keystroke.key.as_str();
        let mods = e.keystroke.modifiers;
        if key == "s" && mods == Modifiers::secondary_key(cx) {
            self.finish_preferences(true, w, cx);
        } else if key == "tab" && (mods == Modifiers::default() || mods == Modifiers::shift()) {
            let font = p.hex.read(cx).focus.is_focused(w);
            if font {
                p.scroll.scroll_to_bottom();
            } else {
                p.scroll.scroll_to_item(5);
            }
            select_all(if font { &p.font } else { &p.hex }, w, cx);
        } else if mods == Modifiers::default() {
            match key {
                "escape" => self.finish_preferences(false, w, cx),
                "enter" => self.finish_preferences(true, w, cx),
                _ => return,
            }
        } else {
            return;
        }
        cx.stop_propagation();
    }
}

fn button(label: &'static str) -> Stateful<Div> {
    div()
        .id(label)
        .px_3()
        .py_1()
        .rounded_md()
        .flex_none()
        .text_size(px(14.))
        .bg(rgb(0x24364b))
        .hover(|s| s.bg(rgb(0x324a64)))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .child(label)
}

fn row() -> Div {
    div().flex().flex_none().items_center().gap_2()
}

fn label(text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .text_color(rgb(0xb2c5de))
        .child(text.into())
}

impl Editor {
    fn preview(&self) -> Div {
        let t = self.options.theme;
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
            .p_3()
            .font_family(self.options.font_family.clone())
            .text_size(px(font))
            .line_height(px(font * 1.25))
            .text_color(rgb(t.foreground.0))
            .child(div().truncate().child("$ cargo test"))
            .child(
                div()
                    .truncate()
                    .text_color(rgb(t.ansi[2].0))
                    .child("test result: ok"),
            );
        let chat_font = f32::from(self.options.chat_size);
        let chat = div()
            .text_size(px(chat_font))
            .line_height(px(chat_font + 6.))
            .flex_1()
            .min_w_0()
            .p_2()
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
                        .child(div().flex_1().truncate().child(tr("Ask a question")))
                        .child(
                            div()
                                .px_2()
                                .rounded_md()
                                .bg(rgb(t.accent.0))
                                .text_color(rgb(t.accent.ink(0xffffff)))
                                .child("↑"),
                        ),
                ),
            );
        div()
            .flex_none()
            .text_size(px(13.))
            .rounded_lg()
            .overflow_hidden()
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
                    .text_size(px(12.))
                    .child(tr("Live preview"))
                    .child(div().flex_1())
                    .child(msg(
                        "Terminal {} px    ·    Chat {} px",
                        &[&self.options.font_size, &self.options.chat_size],
                    )),
            )
    }

    fn stepper(
        name: &'static str,
        value: u8,
        range: std::ops::RangeInclusive<u8>,
        set: fn(&mut Preferences, u8),
        cx: &Context<Tabs>,
    ) -> Div {
        let step = |delta: i8| {
            let next = value.saturating_add_signed(delta);
            div()
                .id((name, usize::from(delta > 0)))
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .bg(rgb(0x24364b))
                .child(if delta > 0 { "+" } else { "−" })
                .map(|s| {
                    if range.contains(&next) {
                        s.cursor_pointer()
                            .hover(|s| s.bg(rgb(0x324a64)))
                            .on_click(cx.listener(move |tabs, _, w, cx| {
                                tabs.edit_preferences(w, cx, |p, _, _| set(&mut p.options, next))
                            }))
                    } else {
                        s.opacity(0.45)
                    }
                })
        };
        div().flex_none().ml_2().child(label(tr(name))).child(
            row()
                .my_2()
                .child(step(-1))
                .child(div().w(px(21.)).text_center().child(value.to_string()))
                .child(step(1)),
        )
    }

    fn language_choices(&self, cx: &Context<Tabs>) -> Div {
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
                button(language.name())
                    .px_2()
                    .when(self.options.language == language, |s| {
                        s.bg(rgb(crate::SKY))
                            .text_color(rgb(0x082439))
                            .hover(|s| s.bg(rgb(0x7dd3fc)))
                    })
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, _, _| p.options.language = language)
                    }))
            }))
    }

    fn font_choices(&self, cx: &Context<Tabs>) -> Div {
        let input = self.font.read(cx).text().trim();
        let query = if input == self.options.font_family.as_str() || input.is_empty() {
            "mono".to_owned()
        } else {
            input.to_lowercase()
        };
        let mut choices = row().mt_2().h(px(28.)).child(label(tr("Installed")));
        for (i, name) in self
            .families
            .iter()
            .filter(|f| f.to_lowercase().contains(&query))
            .take(3)
            .enumerate()
        {
            let family = name.clone();
            choices = choices.child(
                div()
                    .id(("family", i))
                    .min_w_0()
                    .flex_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .text_size(px(13.))
                    .truncate()
                    .bg(rgb(0x203147))
                    .text_color(rgb(0xc3ddff))
                    .when(name == input, |s| s.text_color(rgb(crate::SKY)))
                    .hover(|s| s.bg(rgb(0x324a64)))
                    .cursor_pointer()
                    .tooltip(tip(name.clone()))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, w, cx| {
                            p.font.update(cx, |f, cx| f.set_text(family.clone(), cx));
                            select_all(&p.font, w, cx);
                        })
                    }))
                    .child(name.clone()),
            );
        }
        choices
    }

    pub(super) fn render(&self, card: Div, cx: &Context<Tabs>) -> Div {
        let mut t = self.options.theme;
        let mut presets = row().child(
            div()
                .flex_1()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr("Appearance")),
        );
        for name in ["Sky", "Orchid", "Ember"] {
            let colors = preset(name);
            presets = presets.child(
                button(tr(name))
                    .text_color(rgb(colors.accent.0))
                    .border_1()
                    .border_color(rgb(0x344962))
                    .bg(rgb(colors.toolbar.0))
                    .when(t == colors, |s| {
                        s.border_color(rgb(colors.accent.0)).bg(rgb(colors.tab.0))
                    })
                    .on_click(cx.listener(move |tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, w, cx| {
                            p.options.theme = colors;
                            p.choose(0, w, cx);
                        })
                    })),
            );
        }
        let swatch = |i: usize, color: Color| {
            div()
                .id(("color", i))
                .flex_1()
                .min_w_0()
                .cursor_pointer()
                .rounded_md()
                .border_1()
                .border_color(rgb(0x354763))
                .when(self.selected == i, |s| {
                    s.border_color(rgb(0xf4f8ff)).border_2()
                })
                .hover(|s| s.border_color(rgb(0x7dd3fc)))
                .on_click(cx.listener(move |tabs, _, w, cx| {
                    tabs.edit_preferences(w, cx, |p, w, cx| p.choose(i, w, cx))
                }))
                .bg(rgb(color.0))
                .text_color(rgb(color.ink(0xd9e2ef)))
        };
        let mut body = div()
            .id("settings-scroll")
            .track_scroll(&self.scroll)
            .min_h_0()
            .overflow_y_scroll()
            .child(presets)
            .child(div().mt_3().child(self.preview()));
        let mut target = format!("ANSI {}", self.selected.saturating_sub(10));
        for (r, group) in slots(&mut t).chunks(5).enumerate() {
            let mut line = row().mt_2();
            for (j, (name, color)) in group.iter().enumerate() {
                let i = r * 5 + j;
                if self.selected == i {
                    target = name.to_string()
                }
                line = line.child(
                    swatch(i, **color)
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(13.))
                        .child(*name),
                );
            }
            body = body.child(line);
        }
        let mut ansi = row().gap_1().mt_2();
        for (i, color) in t.ansi.into_iter().enumerate() {
            ansi = ansi.child(
                swatch(10 + i, color)
                    .h(px(26.))
                    .tooltip(tip(format!("ANSI {i}    {}", String::from(color)))),
            );
        }
        body = body
            .child(ansi)
            .child(
                row()
                    .mt_2()
                    .child(div().w(px(95.)).child(target))
                    .child(div().w(px(132.)).child(self.hex.clone()))
                    .child(
                        label(tr("Select a colour and enter #RRGGBB."))
                            .flex_1()
                            .min_w_0(),
                    ),
            )
            .child(div().my_2().h(px(1.)).bg(rgb(0x30435a)))
            .child(self.language_choices(cx))
            .child(
                row()
                    .mt_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(label(tr("Monospace font")))
                            .child(div().mt_1().child(self.font.clone())),
                    )
                    .child(Self::stepper(
                        "Terminal px",
                        self.options.font_size,
                        10..=32,
                        |p, n| p.font_size = n,
                        cx,
                    ))
                    .child(Self::stepper(
                        "Chat px",
                        self.options.chat_size,
                        12..=24,
                        |p, n| p.chat_size = n,
                        cx,
                    ))
                    .child(Self::stepper(
                        "Wheel lines",
                        self.options.wheel_lines,
                        1..=20,
                        |p, n| p.wheel_lines = n,
                        cx,
                    )),
            )
            .child(self.font_choices(cx));
        let header = row()
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(21.))
                    .child(tr("Settings")),
            )
            .child(
                button(tr("Remote hosts")).on_click(cx.listener(|tabs, _, w, cx| {
                    if let Some(Panel::Preferences(p)) = &mut tabs.panel {
                        if p.composing(cx) {
                            return;
                        }
                        if p.sync(cx).is_err() || &p.options != cx.global::<Preferences>() {
                            p.error = Some(
                                tr("Save or cancel your changes before opening Remote hosts.")
                                    .into(),
                            );
                            cx.notify();
                            return;
                        }
                    }
                    tabs.open_hosts(w, cx)
                })),
            );
        let actions = row()
            .child(
                button(tr("Reset"))
                    .tooltip(tip(tr(
                        "Restore default settings, including the system language",
                    )))
                    .on_click(cx.listener(|tabs, _, w, cx| {
                        tabs.edit_preferences(w, cx, |p, w, cx| {
                            p.options = Preferences::default();
                            p.font.update(cx, |f, cx| {
                                f.set_text(p.options.font_family.to_string(), cx)
                            });
                            p.choose(0, w, cx);
                            p.scroll.scroll_to_item(0);
                        })
                    })),
            )
            .child(
                label(
                    self.error.clone().unwrap_or_else(|| {
                        tr("Applies to this window and new windows.").to_owned()
                    }),
                )
                .flex_1()
                .min_w_0()
                .when(self.error.is_some(), |s| s.text_color(rgb(0xffbf93))),
            )
            .child(
                button(tr("Cancel"))
                    .on_click(cx.listener(|tabs, _, w, cx| tabs.finish_preferences(false, w, cx))),
            )
            .child(
                button(tr("Save"))
                    .bg(rgb(crate::SKY))
                    .text_color(rgb(0x082439))
                    .hover(|s| s.bg(rgb(0x7dd3fc)))
                    .on_click(cx.listener(|tabs, _, w, cx| tabs.finish_preferences(true, w, cx))),
            );
        card.max_w(px(750.))
            .child(header)
            .child(body)
            .child(actions)
    }
}
