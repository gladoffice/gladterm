//! Window-level controls stay outside individual PTY views. Menu commands
//! follow the same input-method and draft checks as their keyboard shortcuts.
use super::{
    Action, Client, Harness, Mode, Tabs,
    layout::{Axis, Tile},
};
use crate::{BAR, Handoff, MONO, theme::Theme};
use gpui::{
    Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton, ResizeEdge, Stateful, Window,
    div, prelude::*, px, rgb,
};

const HOVER: u32 = 0x30445d;

struct Tip(gpui::SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_2()
            .max_w(px(400.))
            .rounded_md()
            .shadow_md()
            .font_family("sans-serif")
            .text_size(px(13.))
            .line_height(px(18.))
            .bg(rgb(0x26374d))
            .text_color(rgb(0xf0f6ff))
            .child(self.0.clone())
    }
}

fn tip(
    text: impl Into<gpui::SharedString>,
) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

fn button(cx: &gpui::App, label: &'static str, width: f32, selected: bool) -> Stateful<Div> {
    div()
        .id(label)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(30.))
        .w(px(width))
        .rounded_md()
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(14.))
        .text_color(rgb(Theme::get(cx).toolbar.ink(0xc5d5e9)))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, win, _| win.prevent_default())
        .child(label)
        .when(selected, |s| {
            let accent = Theme::get(cx).accent;
            s.bg(rgb(accent.0)).text_color(rgb(accent.ink(0xffffff)))
        })
        .when(!selected, |s| {
            s.hover(|s| s.bg(rgb(HOVER)).text_color(rgb(0xffffff)))
        })
}

impl Tabs {
    pub(super) fn toolbar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let strip = Theme::get(cx).toolbar;
        let bar = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(BAR))
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(10.))
            .bg(rgb(strip.0))
            .font_family("sans-serif")
            .text_size(px(14.))
            .text_color(rgb(strip.ink(0xd9e2ef)))
            .on_mouse_down(MouseButton::Left, |event, w, _| {
                if w.default_prevented() || w.is_fullscreen() {
                    return;
                }
                w.prevent_default();
                if event.click_count == 2 {
                    w.zoom_window();
                } else {
                    w.start_window_move();
                }
            });
        let bar = if self.panel.is_some() {
            bar.child(div().flex_1().pl_2().child("GladTerm"))
        } else {
            let client = &self.pages[self.current].1;
            let bar = if matches!(
                client.read(cx).mode,
                Mode::Sending { .. } | Mode::Review { .. }
            ) {
                bar
            } else {
                bar.child(
                    div()
                        .id("app-menu")
                        .tooltip(tip("GladTerm menu"))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(36.))
                        .cursor_pointer()
                        .rounded_lg()
                        .hover(|s| s.bg(rgb(HOVER)))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(|this, _, w, cx| this.open_menu(w, cx)))
                        .child(gpui::img(self.logo.clone()).size(px(25.))),
                )
                .child(self.tab_strip(window, cx))
                .when(
                    window.viewport_size().width >= px(760.)
                        && self.docks.yazi != Some(self.pages[self.current].0)
                        && !matches!(client.read(cx).mode, Mode::Disconnected),
                    |bar| bar.child(self.pane_controls(cx)),
                )
            };
            client.update(cx, |page, cx| page.controls(bar, window, cx))
        };
        let control = |name: &'static str, glyph: &'static str| {
            div()
                .id(name)
                .w(px(38.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(strip.ink(0xc9d9ed)))
                .text_size(px(19.))
                .hover(move |s| {
                    s.bg(rgb(if name == "close" { 0xc43e52 } else { HOVER }))
                        .text_color(rgb(0xffffff))
                })
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .child(glyph)
        };
        bar.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .h_full()
                .child(div().w(px(1.)).h(px(20.)).bg(rgb(0x36485d)))
                .child(control("minimize", "−").on_click(|_, w, _| w.minimize_window()))
                .child(
                    control("fullscreen", if window.is_fullscreen() { "❐" } else { "□" })
                        .on_click(|_, w, _| w.toggle_fullscreen()),
                )
                .child(
                    control("close", "×").on_click(cx.listener(|this, _, w, cx| {
                        if this.should_close(w, cx) {
                            w.remove_window();
                        }
                    })),
                ),
        )
    }

    fn pane_controls(&self, cx: &Context<Self>) -> Div {
        let theme = Theme::get(cx);
        let mut tools = div().flex_none().flex().gap_1().items_center();
        if self.can_zoom() {
            let zoomed = self.zoomed.is_some();
            tools = tools.child(
                button(cx, if zoomed { "Restore" } else { "Zoom" }, 68., zoomed)
                    .tooltip(tip("Toggle pane zoom    Ctrl+Shift+Z"))
                    .on_click(cx.listener(|t, _, w, cx| t.choose_action(Action::ZoomPane, w, cx))),
            );
        }
        for (axis, label) in [
            (Axis::Across, "Split right    Ctrl+Shift+→"),
            (Axis::Down, "Split below    Ctrl+Shift+↓"),
        ] {
            let frame = div()
                .w(px(18.))
                .h(px(15.))
                .rounded(px(3.))
                .border_1()
                .border_color(rgb(theme.toolbar.ink(0xb6c9e0)))
                .flex()
                .justify_end()
                .p(px(2.))
                .when(axis == Axis::Down, |s| s.flex_col())
                .child(
                    div()
                        .bg(rgb(theme.accent.0))
                        .rounded(px(1.))
                        .when(axis == Axis::Across, |s| s.h_full().w(px(5.)))
                        .when(axis == Axis::Down, |s| s.w_full().h(px(4.))),
                );
            tools = tools.child(
                div()
                    .id(label)
                    .size(px(30.))
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .tooltip(tip(label))
                    .hover(|s| s.bg(rgb(HOVER)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(
                        cx.listener(move |t, _, w, cx| t.choose_action(Action::Split(axis), w, cx)),
                    )
                    .child(frame),
            );
        }
        tools
    }

    fn tab_strip(&self, window: &Window, cx: &Context<Self>) -> Div {
        let theme = Theme::get(cx);
        let mut row = div()
            .id("tabs")
            .min_w_0()
            .flex()
            .h_full()
            .items_end()
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .gap(px(3.));
        for (index, group) in self.groups.iter().enumerate() {
            let id = group.selected;
            let page = self.pages[self.index(id)].1.read(cx);
            let selected = index == self.group;
            let single = matches!(group.tree, Tile::Pane(_));
            let select = self.group_action(index);
            let title = self.tab_title(index, cx);
            let wide = group.name.is_some() || page.chat.is_some() || page.route.host().is_some();
            let tab = div()
                .id(("session", id))
                .tooltip(tip(format!("{title}    ·    Right-click to rename")))
                .min_w(px(112.))
                .flex()
                .items_center()
                .h(px(42.))
                .w(px(if wide { 186. } else { 150. }))
                .rounded_t(px(10.))
                .pl(px(13.))
                .pr(px(8.))
                .text_color(rgb(theme.tab.ink(0xa6b8cf)))
                .bg(rgb(theme.tab.0))
                .when(selected, |s| {
                    let active = if page.in_chat() {
                        theme.chat
                    } else {
                        theme.background
                    };
                    s.bg(rgb(active.0))
                        .text_color(rgb(active.ink(0xe4efff)))
                        .font_weight(FontWeight::MEDIUM)
                })
                .when(!selected, |s| {
                    s.hover(|s| s.bg(rgb(HOVER)).text_color(rgb(0xffffff)))
                })
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, w, cx| {
                        w.prevent_default();
                        this.choose_action(Action::RenameTab(index), w, cx);
                    }),
                )
                .on_click(cx.listener(move |this, _, w, cx| this.choose_action(select, w, cx)))
                .child(
                    div()
                        .mr_2()
                        .flex_none()
                        .when(selected, |s| s.text_color(rgb(theme.accent.0)))
                        .map(|s| {
                            if !single {
                                s.text_size(px(18.)).child("▥")
                            } else if let Some(chat) = &page.chat {
                                let (icon, color) = chat.harness.icon();
                                s.text_size(px(19.)).text_color(rgb(color)).child(icon)
                            } else {
                                s.font_family(MONO).child(">_")
                            }
                        }),
                )
                .child(div().flex_1().min_w_0().truncate().child(title))
                .when(id == self.pages[self.current].0, |s| {
                    s.child(
                        button(cx, "×", 22., false)
                            .tooltip(tip("Detach active pane    Ctrl+Shift+W"))
                            .h(px(22.))
                            .text_size(px(17.))
                            .on_click(cx.listener(|this, _, w, cx| {
                                cx.stop_propagation();
                                this.choose_action(Action::Detach, w, cx);
                            })),
                    )
                });
            row = row.child(tab);
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .h_full()
            .items_center()
            .gap_1()
            .child(row)
            .when(
                !matches!(self.pages[self.current].1.read(cx).mode, Mode::Disconnected),
                |s| {
                    s.child(
                        button(cx, "+", 32., false)
                            .tooltip(tip("New tab    Ctrl+Shift+T"))
                            .text_size(px(22.))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.choose_action(Action::Open, w, cx)
                            })),
                    )
                },
            )
            .when(window.viewport_size().width >= px(640.), |s| {
                s.child(
                    button(cx, "⌄", 26., false)
                        .text_size(px(19.))
                        .tooltip(tip("Search tabs    Ctrl+Shift+G"))
                        .on_click(
                            cx.listener(|t, _, w, cx| t.choose_action(Action::SearchTabs, w, cx)),
                        ),
                )
            })
            .child(div().flex_none().w(px(20.)))
    }

    fn choose_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.pages[self.current].1.update(cx, |page, cx| {
            page.request(Handoff::Tab(action), w, cx);
        });
    }
}

impl Client {
    fn controls(&self, bar: Div, window: &Window, cx: &Context<Self>) -> Div {
        if matches!(self.mode, Mode::Sending { .. }) {
            return bar.child(div().flex_1().child("Pasting…"));
        }
        if let Mode::Review { preview, .. } = &self.mode {
            return bar
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(Theme::get(cx).accent.0))
                        .child("Paste  →"),
                )
                .child(
                    div()
                        .id("paste-preview")
                        .flex_1()
                        .min_w_0()
                        .max_h(px(48.))
                        .overflow_y_scroll()
                        .font_family(MONO)
                        .whitespace_normal()
                        .line_height(px(19.))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .child(preview.clone()),
                )
                .child(
                    button(cx, "Cancel", 90., false)
                        .on_click(cx.listener(|this, _, w, cx| this.show_grid(w, cx))),
                )
                .child(
                    button(cx, "Paste once", 112., true)
                        .on_click(cx.listener(|this, _, w, cx| this.confirm(w, cx))),
                );
        }
        let compact = window.viewport_size().width < px(760.);
        let reading = matches!(self.mode, Mode::Reader(_));
        let bar = bar.when(self.reader.hidden_draft(cx).is_some(), |bar| {
            bar.child(button(cx, "Copy draft", 94., false).on_click(cx.listener(
                |this, _, _, cx| {
                    if let Some(text) = this.reader.hidden_draft(cx) {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
                        let _ = this.reader.remember(cx);
                        if !matches!(this.mode, Mode::Paused | Mode::Disconnected) {
                            this.status("Copied local draft. Terminal input unchanged.", cx);
                        }
                    }
                },
            )))
        });
        if matches!(self.mode, Mode::Disconnected) {
            return bar.child(
                button(cx, "Reconnect", 106., false)
                    .text_color(rgb(0xffacb3))
                    .on_click(cx.listener(|client, _, w, cx| {
                        client.request(Handoff::Tab(Action::Reconnect), w, cx)
                    })),
            );
        }
        let label =
            if self.chat.is_some() && self.plugins.as_ref().is_some_and(|p| p.plugin == "events") {
                "Chat"
            } else if self.plugins.is_some() {
                "Reader"
            } else {
                "Off"
            };
        bar.when_some(
            self.event_draft().filter(|_| !self.in_chat()),
            |bar, open| {
                bar.child(button(cx, "Draft", 78., open).on_click(
                    cx.listener(|this, _, w, cx| this.request(Handoff::EventDraft, w, cx)),
                ))
            },
        )
        .when(self.view.watching(), |bar| {
            bar.child(
                button(cx, "Take control", 118., false)
                    .text_color(rgb(0xffd69a))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.request(Handoff::Tab(Action::Access), w, cx)
                    })),
            )
        })
        .child(
            div()
                .flex_none()
                .flex()
                .p(px(3.))
                .rounded_lg()
                .bg(rgb(Theme::get(cx).background.0))
                .child(
                    button(cx, "Terminal", if compact { 78. } else { 100. }, !reading)
                        .tooltip(tip("Original terminal    F6"))
                        .on_click(cx.listener(|page, _, w, cx| page.show_grid(w, cx))),
                )
                .child(
                    button(cx, label, if compact { 64. } else { 94. }, reading).on_click(
                        cx.listener(|this, _, w, cx| {
                            let target = if this.plugins.is_some() {
                                Handoff::Reader
                            } else {
                                Handoff::Tab(Action::Plugins)
                            };
                            this.request(target, w, cx)
                        }),
                    ),
                ),
        )
    }
}

pub(super) struct AppMenu {
    items: Vec<(&'static str, &'static str, Handoff)>,
    cursor: Option<usize>,
    previous_focus: FocusHandle,
}

impl Tabs {
    fn open_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let client = &self.pages[self.current].1;
        if client.read(cx).composing(cx) {
            return client.update(cx, |page, cx| page.status(crate::COMPOSING, cx));
        }
        let mut items = vec![];
        if matches!(client.read(cx).mode, Mode::Disconnected) {
            items.push(("Reconnect", "F5", Handoff::Tab(Action::Reconnect)));
        } else {
            items.push(("New tab", "Ctrl+Shift+T", Handoff::Tab(Action::Open)));
            if self.launchers.is_some() && client.read(cx).route.host().is_none() {
                items.extend([
                    (
                        "New Claude Code",
                        "Ctrl+Shift+A",
                        Handoff::Tab(Action::Chat(Harness::Claude)),
                    ),
                    (
                        "New Codex",
                        "Ctrl+Shift+D",
                        Handoff::Tab(Action::Chat(Harness::Codex)),
                    ),
                ]);
            }
            items.extend([
                ("Sessions", "Ctrl+Shift+O", Handoff::Tab(Action::Sessions)),
                ("Layout", "Ctrl+Shift+L", Handoff::Tab(Action::Layout)),
                ("Plugins", "Ctrl+Shift+P", Handoff::Tab(Action::Plugins)),
            ]);
            match client.read(cx).mode {
                Mode::Terminal => items.push(("Find", "Ctrl+Shift+F", Handoff::Tab(Action::Find))),
                Mode::Reader(_) => items.push(("Reload", "F5", Handoff::Reader)),
                _ => {}
            }
        }
        items.extend([
            (
                "Search tabs",
                "Ctrl+Shift+G",
                Handoff::Tab(Action::SearchTabs),
            ),
            (
                "Rename tab",
                "Ctrl+Shift+R",
                Handoff::Tab(Action::RenameTab(self.group)),
            ),
            (
                "Connect to host…",
                "Ctrl+Shift+H",
                Handoff::Tab(Action::Hosts),
            ),
            ("Settings", "Ctrl+,", Handoff::Tab(Action::Preferences)),
            ("Detach pane", "Ctrl+Shift+W", Handoff::Tab(Action::Detach)),
        ]);
        let previous_focus = w
            .focused(cx)
            .unwrap_or_else(|| client.read(cx).focus.clone());
        self.app_menu = Some(AppMenu {
            items,
            cursor: None,
            previous_focus,
        });
        w.focus(&self.panel_focus, cx);
        cx.notify();
    }

    pub(super) fn dismiss_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.app_menu.take() {
            if self.panel_focus.is_focused(w) {
                w.focus(&menu.previous_focus, cx);
            }
            cx.notify();
        }
    }

    fn app_menu_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(menu) = &mut self.app_menu else {
            return;
        };
        let n = menu.items.len();
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss_menu(w, cx),
            "up" => menu.cursor = Some((menu.cursor.unwrap_or(0) + n - 1) % n),
            "down" => menu.cursor = Some(menu.cursor.map_or(0, |i| (i + 1) % n)),
            "enter" if let Some(i) = menu.cursor => {
                let target = menu.items[i].2;
                self.dismiss_menu(w, cx);
                self.pages[self.current]
                    .1
                    .update(cx, |page, cx| page.keyboard_switch(target, w, cx));
            }
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn render_app_menu(&self, menu: &AppMenu, w: &Window, cx: &Context<Self>) -> Div {
        // Keep the last command accessible even at the 360px minimum height.
        let row_height =
            ((f32::from(w.viewport_size().height) - BAR - 34.) / menu.items.len() as f32).min(32.);
        let mut popup = div()
            .absolute()
            .left(px(10.))
            .top(px(BAR - 4.))
            .flex()
            .flex_col()
            .w(px(268.))
            .p(px(5.))
            .rounded_lg()
            .shadow_lg()
            .border_1()
            .border_color(rgb(0x40516a))
            .bg(rgb(0x1b2839))
            .text_size(px(14.))
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            });
        for (i, &(label, shortcut, target)) in menu.items.iter().enumerate() {
            if matches!(target, Handoff::Tab(Action::Sessions | Action::Detach)) {
                popup = popup.child(div().mx_2().my_1().h(px(1.)).bg(rgb(0x344962)));
            }
            popup = popup.child(
                div()
                    .id(("menu-command", i))
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(row_height))
                    .px_3()
                    .rounded_md()
                    .cursor_pointer()
                    .when(menu.cursor == Some(i), |s| s.bg(rgb(HOVER)))
                    .hover(|s| s.bg(rgb(HOVER)))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.dismiss_menu(w, cx);
                        this.pages[this.current]
                            .1
                            .update(cx, |page, cx| page.request(target, w, cx));
                    }))
                    .child(label)
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(0x9aafca))
                            .child(shortcut),
                    ),
            );
        }
        // Keep clicks outside the popup and unbound keys away from the PTY.
        div()
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.panel_focus)
            .capture_key_down(cx.listener(Self::app_menu_key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    this.dismiss_menu(w, cx);
                }),
            )
            .child(popup)
    }
}

// With client-side decorations, the compositor needs a resize request from
// the application. Keep the hit targets in the window's outer padding.
pub(super) fn resize_handles(window: &Window) -> Vec<Div> {
    use ResizeEdge::*;
    if window.is_fullscreen()
        || window.is_maximized()
        || matches!(window.window_decorations(), gpui::Decorations::Server)
    {
        return vec![];
    }
    let handle = |edge| {
        div()
            .absolute()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                w.start_window_resize(edge);
            })
    };
    vec![
        handle(Top).top_0().w_full().h(px(4.)).cursor_ns_resize(),
        handle(Bottom)
            .bottom_0()
            .w_full()
            .h(px(4.))
            .cursor_ns_resize(),
        handle(Left).left_0().h_full().w(px(4.)).cursor_ew_resize(),
        handle(Right)
            .right_0()
            .h_full()
            .w(px(4.))
            .cursor_ew_resize(),
        handle(TopLeft)
            .top_0()
            .left_0()
            .size(px(9.))
            .cursor_nwse_resize(),
        handle(TopRight)
            .top_0()
            .right_0()
            .size(px(9.))
            .cursor_nesw_resize(),
        handle(BottomLeft)
            .bottom_0()
            .left_0()
            .size(px(9.))
            .cursor_nesw_resize(),
        handle(BottomRight)
            .bottom_0()
            .right_0()
            .size(px(9.))
            .cursor_nesw_resize(),
    ]
}
