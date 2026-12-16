//! Window-level controls stay outside individual PTY views. Menu commands
//! follow the same input-method and draft checks as their keyboard shortcuts.
use super::{Action, Client, Close, Mode, Tabs, layout::Axis};
use crate::{
    BAR, Handoff, MONO,
    i18n::{msg, tr},
    theme::{Color, Theme, ui_text},
};
use gladterm_control::Action as Cmd;
use gpui::{
    Context, Div, FocusHandle, FontWeight, KeyDownEvent, MouseButton, Pixels, Point, ResizeEdge,
    ScrollHandle, SharedString, Stateful, Window, anchored, div, point, prelude::*, px, rgb,
};

struct TabDrag(u64);

struct TabPreview {
    title: SharedString,
    scroll: ScrollHandle,
    cursor: Point<Pixels>,
}

// Use the same scrolled, variable-width tab bounds for the marker and drop.
fn insertion(scroll: &ScrollHandle, pointer: Point<Pixels>) -> Option<(usize, Pixels)> {
    let strip = scroll.bounds();
    if !strip.contains(&pointer) {
        return None;
    }
    let offset = scroll.offset().x;
    let mut slot = 0;
    let mut edge = strip.left() + offset;
    while let Some(tab) = scroll.bounds_for_item(slot) {
        if pointer.x < tab.center().x + offset {
            break;
        }
        edge = tab.right() + offset;
        slot += 1;
    }
    Some((slot, edge.min(strip.right() - px(3.)).max(strip.left())))
}

impl Render for TabPreview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pointer = w.mouse_position();
        let accent = Theme::get(cx).accent;
        let preview = div().relative().child(
            div()
                .absolute()
                .left(self.cursor.x + px(10.))
                .top(self.cursor.y + px(14.))
                .px_3()
                .py_1()
                .max_w(px(220.))
                .truncate()
                .rounded_md()
                .shadow_md()
                .font_family(cx.global::<crate::theme::Preferences>().ui_family.clone())
                .text_size(ui_text(cx, 14.))
                .bg(rgb(accent.0))
                .text_color(rgb(accent.ink(0xffffff)))
                .child(self.title.clone()),
        );
        let Some((_, edge)) = insertion(&self.scroll, pointer) else {
            return preview;
        };
        let strip = self.scroll.bounds();
        let offset = self.scroll.offset();
        let step = if pointer.x < strip.left() + px(20.) {
            px(6.)
        } else if pointer.x > strip.right() - px(20.) {
            px(-6.)
        } else {
            px(0.)
        };
        let next = (offset.x + step).clamp(-self.scroll.max_offset().x, px(0.));
        if next != offset.x {
            cx.on_next_frame(w, move |this, w, cx| {
                if cx.has_active_drag() {
                    this.scroll.set_offset(point(next, offset.y));
                    w.refresh();
                }
            });
        }
        let origin = pointer - self.cursor;
        preview.child(
            div()
                .absolute()
                .left(edge - origin.x)
                .top(strip.top() + px(8.) - origin.y)
                .w(px(3.))
                .h(px(BAR - 10.))
                .rounded_full()
                .bg(rgb(accent.0)),
        )
    }
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx);
        let base = theme.toolbar.mix(theme.accent, 10);
        div()
            .px_3()
            .py_2()
            .max_w(px(400.))
            .rounded_md()
            .shadow_md()
            .font_family(cx.global::<crate::theme::Preferences>().ui_family.clone())
            .text_size(ui_text(cx, 13.))
            .line_height(px(18.))
            .bg(rgb(base.0))
            .text_color(rgb(base.ink(0xf0f6ff)))
            .child(self.0.clone())
    }
}

pub(crate) fn tip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

pub(super) fn cursor_marker(accent: Color) -> Div {
    div()
        .absolute()
        .left(px(3.))
        .top(px(6.))
        .bottom(px(6.))
        .w(px(2.))
        .rounded_full()
        .bg(rgb(accent.0))
}

fn button(cx: &gpui::App, label: &'static str, width: f32, selected: bool) -> Stateful<Div> {
    let theme = Theme::get(cx);
    let hover = theme.toolbar.mix(theme.accent, 17);
    div()
        .id(label)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(30.))
        .min_w(px(width))
        .px_1()
        .whitespace_nowrap()
        .rounded_md()
        .font_weight(FontWeight::MEDIUM)
        .text_size(ui_text(cx, 14.))
        .text_color(rgb(theme.toolbar.ink(0xc5d5e9)))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, win, _| win.prevent_default())
        .child(tr(label))
        .when(selected, |s| {
            let accent = theme.accent;
            s.bg(rgb(accent.0)).text_color(rgb(accent.ink(0xffffff)))
        })
        .when(!selected, |s| {
            s.hover(|s| s.bg(rgb(hover.0)).text_color(rgb(hover.ink(0xffffff))))
                .active(|s| s.bg(rgb(theme.toolbar.mix(theme.accent, 28).0)))
        })
}

impl Tabs {
    pub(super) fn toolbar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        use crate::platform::window::TitleDrag;
        // The compositor must see the restored surface commit before the move.
        if matches!(self.title_drag, TitleDrag::Restoring) && !window.is_maximized() {
            cx.on_next_frame(window, |tabs, w, _| {
                if matches!(tabs.title_drag, TitleDrag::Restoring) && !w.is_fullscreen() {
                    tabs.title_drag = TitleDrag::Idle;
                    w.start_window_move();
                }
            });
        }
        let theme = self.window_theme(cx);
        let strip = theme.toolbar;
        let hover = strip.mix(theme.accent, 17);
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
            .font_family(cx.global::<crate::theme::Preferences>().ui_family.clone())
            .text_size(ui_text(cx, 14.))
            .text_color(rgb(strip.ink(0xd9e2ef)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|tabs, event, w, cx| tabs.title_drag.press(event, w, cx)),
            );
        let bar = if self.panel.is_some() {
            bar.child(gpui::img(self.logo.clone()).ml(px(5.)).size(px(25.)))
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("GladTerm"),
                )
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
                        .tooltip(tip(tr("GladTerm menu")))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(36.))
                        .cursor_pointer()
                        .rounded_lg()
                        .hover(|s| s.bg(rgb(hover.0)))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(|this, _, w, cx| this.open_menu(w, cx)))
                        .relative()
                        .child(gpui::img(self.logo.clone()).size(px(25.)))
                        .when(self.board.as_ref().is_some_and(|b| b.unread() > 0), |b| {
                            b.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .right_0()
                                    .size(px(12.))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(rgb(strip.0))
                                    .bg(rgb(0xffbb65)),
                            )
                        }),
                )
                .child(self.tab_strip(window, cx))
                .when_some(
                    self.events
                        .as_ref()
                        .and_then(|e| e.labels.status.as_ref())
                        .filter(|_| window.viewport_size().width >= px(1050.)),
                    |bar, status| {
                        bar.child(
                            div()
                                .id("window-status")
                                .max_w(px(160.))
                                .truncate()
                                .text_color(rgb(strip.ink(0xc9d9ed)))
                                .tooltip(tip(status.clone()))
                                .child(status.clone()),
                        )
                    },
                )
                .when(
                    window.viewport_size().width >= px(760.)
                        && self.docks.yazi != Some(self.pages[self.current].0)
                        && !matches!(client.read(cx).mode, Mode::Disconnected),
                    |bar| bar.child(self.pane_controls(cx)),
                )
            };
            client.update(cx, |page, cx| page.controls(bar, window, cx))
        };
        let control = |name: &'static str, glyph: &'static str, hint: String| {
            let over = if name == "close" {
                Color(0xc43e52)
            } else {
                hover
            };
            div()
                .id(name)
                .tooltip(tip(hint))
                .cursor_pointer()
                .w(px(38.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(strip.ink(0xc9d9ed)))
                .text_size(px(19.))
                .hover(|s| s.bg(rgb(over.0)).text_color(rgb(over.ink(0xffffff))))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .child(glyph)
        };
        bar.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .h_full()
                .child(div().w(px(1.)).h(px(20.)).bg(rgb(hover.0)))
                .child(
                    control("minimize", "−", self.command_hint(Cmd::Minimize))
                        .on_click(|_, w, _| w.minimize_window()),
                )
                .child(
                    control(
                        "fullscreen",
                        if window.is_fullscreen() { "❐" } else { "□" },
                        self.command_hint(Cmd::Fullscreen),
                    )
                    .on_click(|_, w, _| w.toggle_fullscreen()),
                )
                .child(
                    control("close", "×", tr("Close").into()).on_click(cx.listener(
                        |this, _, w, cx| {
                            if this.should_close(w, cx) {
                                w.remove_window();
                            }
                        },
                    )),
                ),
        )
    }

    fn command_hint(&self, action: Cmd) -> String {
        let title = tr(action.spec().title);
        let key = self.keys.label(action);
        if key.is_empty() {
            title.into()
        } else {
            format!("{title}    {key}")
        }
    }

    fn pane_controls(&self, cx: &Context<Self>) -> Div {
        let theme = Theme::get(cx);
        let mut tools = div().flex_none().flex().gap_1().items_center();
        if self.can_zoom() {
            let zoomed = self.zoomed.is_some();
            tools = tools.child(
                button(cx, if zoomed { "Restore" } else { "Zoom" }, 68., zoomed)
                    .tooltip(tip(self.command_hint(Cmd::Zoom)))
                    .on_click(cx.listener(|t, _, w, cx| t.choose_action(Action::ZoomPane, w, cx))),
            );
        }
        for (axis, cmd) in [
            (Axis::Across, Cmd::SplitRight),
            (Axis::Down, Cmd::SplitDown),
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
                    .id(cmd.id())
                    .size(px(30.))
                    .rounded_md()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .tooltip(tip(self.command_hint(cmd)))
                    .hover(|s| s.bg(rgb(theme.toolbar.mix(theme.accent, 17).0)))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(
                        cx.listener(move |t, _, w, cx| t.choose_action(Action::Run(cmd), w, cx)),
                    )
                    .child(frame),
            );
        }
        tools
    }

    pub(super) fn move_tab(&mut self, from: usize, to: usize, w: &Window, cx: &mut Context<Self>) {
        let active = self.groups[self.group].selected;
        let group = self.groups.remove(from);
        self.groups.insert(to, group);
        self.group = self
            .groups
            .iter()
            .position(|g| g.selected == active)
            .unwrap();
        self.update_window_events(w, cx);
        self.scroll.scroll_to_item(to);
        cx.notify();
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
            .on_drop(cx.listener(|this, drag: &TabDrag, w, cx| {
                if let Some((slot, _)) = insertion(&this.scroll, w.mouse_position())
                    && let Some(from) = this.groups.iter().position(|g| g.tree.contains(drag.0))
                {
                    let to = slot - usize::from(slot > from);
                    if from != to {
                        this.choose_action(Action::MoveTab(from, to), w, cx);
                    }
                }
            }))
            .gap(px(3.));
        for (index, group) in self.groups.iter().enumerate() {
            let id = group.selected;
            let page = self.tab_page(group, cx);
            let selected = index == self.group;
            let select = self.group_action(index);
            let title = if selected {
                self.events
                    .as_ref()
                    .and_then(|e| e.labels.tab_title.clone())
            } else {
                None
            };
            let title = SharedString::from(title.unwrap_or_else(|| page.tab_title(group)));
            let surface = if !selected {
                theme.tab
            } else if page.in_chat() {
                theme.chat
            } else {
                theme.background
            };
            let wide = group.name.is_some() || page.chat.is_some() || page.route.host().is_some();
            // The sliver of a scrolled tab must remain a safe target for switching.
            let clipped = self
                .scroll
                .bounds_for_item(index)
                .is_some_and(|b| b.left() + self.scroll.offset().x < self.scroll.bounds().left());
            let tab = div()
                .id(("session", id))
                .when(self.app_menu.is_none(), |s| {
                    s.tooltip(tip(msg(
                        "{}    ·    Right-click for options    ·    Middle-click to close",
                        &[&title],
                    )))
                })
                .min_w(px(112.))
                .relative()
                .flex()
                .items_center()
                .h(px(42.))
                .w(px(if wide { 186. } else { 150. }))
                .rounded_t(px(10.))
                .pl(px(13.))
                .pr(px(8.))
                .text_color(rgb(surface.ink(0xb4c6de)))
                .bg(rgb(surface.0))
                .when(selected, |s| {
                    s.text_color(rgb(surface.ink(0xf0f6ff)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left(px(10.))
                                .right(px(10.))
                                .h(px(2.))
                                .rounded_full()
                                .bg(rgb(theme.accent.0)),
                        )
                })
                .when(!selected, |s| {
                    let hover = surface.mix(theme.accent, 14);
                    s.hover(|s| s.bg(rgb(hover.0)).text_color(rgb(hover.ink(0xffffff))))
                })
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .when(self.groups.len() > 1, |s| {
                    let scroll = self.scroll.clone();
                    let title = title.clone();
                    s.on_drag(TabDrag(id), move |_, cursor, _, cx| {
                        cx.new(|_| TabPreview {
                            title: title.clone(),
                            scroll: scroll.clone(),
                            cursor,
                        })
                    })
                })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, e: &gpui::MouseDownEvent, w, cx| {
                        w.prevent_default();
                        this.tab_menu(index, e.position, w, cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, w, cx| {
                        w.prevent_default();
                        this.choose_action(Action::Close(Close::Tab(index)), w, cx);
                    }),
                )
                .on_click(cx.listener(move |this, e: &gpui::ClickEvent, w, cx| {
                    let action = if e.click_count() == 2 {
                        Action::RenameTab(index)
                    } else {
                        select
                    };
                    this.choose_action(action, w, cx);
                }))
                .child(
                    page.tab_mark(group)
                        .mr_2()
                        .when(selected, |s| s.text_color(rgb(theme.ui().link))),
                )
                .child(div().flex_1().min_w_0().truncate().child(title))
                .when(selected || !clipped, |s| {
                    s.child(
                        button(cx, "×", 22., false)
                            .tooltip(tip(tr("Close tab")))
                            .h(px(22.))
                            .text_color(rgb(surface.ink(0xb4c6de)))
                            .text_size(px(17.))
                            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                                w.prevent_default();
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.choose_action(Action::Close(Close::Tab(index)), w, cx);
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
                            .tooltip(tip(self.command_hint(Cmd::NewTab)))
                            .text_size(px(22.))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.choose_action(Action::Open, w, cx)
                            })),
                    )
                },
            )
            .when(window.viewport_size().width >= px(640.), |s| {
                s.child(
                    button(cx, "", 26., false)
                        .child(crate::icons::search())
                        .tooltip(tip(self.command_hint(Cmd::Search)))
                        .on_click(
                            cx.listener(|t, _, w, cx| t.choose_action(Action::SearchTabs, w, cx)),
                        ),
                )
            })
            .child(div().flex_none().w(px(20.)))
    }

    pub(super) fn choose_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.pages[self.current].1.update(cx, |page, cx| {
            page.request(Handoff::Tab(action), w, cx);
        });
    }
}

impl Client {
    fn controls(&self, bar: Div, window: &Window, cx: &Context<Self>) -> Div {
        let theme = Theme::get(cx);
        if matches!(self.mode, Mode::Sending { .. }) {
            return bar.child(div().flex_1().child(tr("Pasting…")));
        }
        if let Mode::Review { preview, .. } = &self.mode {
            return bar
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(theme.ui().link))
                        .child(tr("Paste  →")),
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
                    .text_color(rgb(theme.toolbar.ink(0xffacb3)))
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
                    .text_color(rgb(theme.toolbar.ink(0xffd69a)))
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
                .bg(rgb(theme.background.0))
                .child(
                    button(cx, "Terminal", if compact { 78. } else { 100. }, !reading)
                        .tooltip(tip(tr("Original terminal    F6")))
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
    items: Vec<(&'static str, String, Handoff)>,
    position: Point<Pixels>,
    cursor: Option<usize>,
    previous_focus: FocusHandle,
}

impl Tabs {
    fn tab_menu(
        &mut self,
        index: usize,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.groups[index].selected == self.pages[self.current].0;
        let mut items = vec![
            (
                "Rename tab",
                if current {
                    self.keys.label(Cmd::Rename)
                } else {
                    String::new()
                },
                Handoff::Tab(Action::RenameTab(index)),
            ),
            (
                "Search tabs",
                self.keys.label(Cmd::Search),
                Handoff::Tab(Action::SearchTabs),
            ),
        ];
        if current && !matches!(self.pages[self.current].1.read(cx).mode, Mode::Disconnected) {
            for cmd in [Cmd::SplitRight, Cmd::SplitDown] {
                items.push((
                    cmd.spec().title,
                    self.keys.label(cmd),
                    Handoff::Tab(Action::Run(cmd)),
                ));
            }
        }
        let close = |target| Handoff::Tab(Action::Close(target));
        items.push(("Close tab", String::new(), close(Close::Tab(index))));
        if self.groups.len() > 1 {
            items.push((
                "Close other tabs",
                String::new(),
                close(Close::Others(index)),
            ));
        }
        if index + 1 < self.groups.len() {
            items.push((
                "Close tabs to the right",
                String::new(),
                close(Close::Right(index)),
            ));
        }
        self.show_menu(items, position, w, cx);
    }

    fn open_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let client = &self.pages[self.current].1;
        let item = |cmd: Cmd| {
            (
                cmd.spec().title,
                self.keys.label(cmd),
                Handoff::Tab(Action::Run(cmd)),
            )
        };
        let mut items = Vec::new();
        if matches!(client.read(cx).mode, Mode::Disconnected) {
            items.push(("Reconnect", "F5".into(), Handoff::Tab(Action::Reconnect)));
        } else {
            items.push(item(Cmd::NewTab));
            if self.launchers.is_some() && client.read(cx).route.host().is_none() {
                items.extend([Cmd::Claude, Cmd::Codex, Cmd::OpenCode].map(item));
            }
            items.extend([Cmd::Sessions, Cmd::Layout, Cmd::Plugins, Cmd::Board].map(item));
            match client.read(cx).mode {
                Mode::Terminal => items.push(item(Cmd::Find)),
                Mode::Reader(_) => items.push(("Reload", "F5".into(), Handoff::Reader)),
                _ => {}
            }
        }
        items.extend(
            [
                Cmd::Palette,
                Cmd::Search,
                Cmd::Rename,
                Cmd::Hosts,
                Cmd::Settings,
                Cmd::Detach,
            ]
            .map(item),
        );
        self.show_menu(items, point(px(10.), px(BAR - 4.)), w, cx);
    }

    fn show_menu(
        &mut self,
        items: Vec<(&'static str, String, Handoff)>,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = &self.pages[self.current].1;
        if client.read(cx).composing(cx) {
            return client.update(cx, |page, cx| page.status(crate::COMPOSING, cx));
        }
        let previous_focus = w
            .focused(cx)
            .unwrap_or_else(|| client.read(cx).focus.clone());
        self.app_menu = Some(AppMenu {
            items,
            position,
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
        w.prevent_default();
        cx.stop_propagation();
        let Some(menu) = &mut self.app_menu else {
            return;
        };
        let n = menu.items.len();
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss_menu(w, cx),
            "home" => menu.cursor = Some(0),
            "end" => menu.cursor = Some(n - 1),
            "up" => menu.cursor = Some((menu.cursor.unwrap_or(0) + n - 1) % n),
            "down" => menu.cursor = Some(menu.cursor.map_or(0, |i| (i + 1) % n)),
            "enter"
                if !event.is_held
                    && let Some(i) = menu.cursor =>
            {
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
        let theme = Theme::get(cx);
        let mut popup = crate::context_menu::popup(cx)
            .w(ui_text(cx, 318.))
            .text_size(ui_text(cx, 14.))
            .border_color(rgb(theme.toolbar.mix(theme.accent, 30).0))
            .p(px(5.))
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            });
        for (i, &(label, ref shortcut, target)) in menu.items.iter().enumerate() {
            if matches!(
                target,
                Handoff::Tab(
                    Action::Run(Cmd::Sessions | Cmd::Detach) | Action::Close(Close::Tab(_))
                )
            ) {
                popup = popup.child(
                    div()
                        .mx_2()
                        .my_1()
                        .h(px(1.))
                        .bg(rgb(theme.toolbar.mix(theme.accent, 18).0)),
                );
            }
            popup = popup.child(
                crate::context_menu::row(
                    label,
                    shortcut.clone(),
                    menu.cursor == Some(i),
                    true,
                    match target {
                        Handoff::Tab(Action::Run(cmd)) => crate::chat::Harness::from_action(cmd),
                        _ => None,
                    },
                    cx,
                )
                .h(px(row_height))
                .when(menu.cursor == Some(i), |s| {
                    s.relative().child(cursor_marker(Color(theme.ui().link)))
                })
                .on_click(cx.listener(move |this, _, w, cx| {
                    this.dismiss_menu(w, cx);
                    this.pages[this.current]
                        .1
                        .update(cx, |page, cx| page.request(target, w, cx));
                })),
            );
        }
        // Keep clicks outside the popup and unbound keys away from the PTY.
        div()
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.panel_focus)
            .capture_key_down(cx.listener(Self::app_menu_key))
            .on_any_mouse_down(cx.listener(|this, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                this.dismiss_menu(w, cx);
            }))
            .child(
                anchored()
                    .position(menu.position)
                    .snap_to_window_with_margin(px(6.))
                    .child(popup),
            )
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
