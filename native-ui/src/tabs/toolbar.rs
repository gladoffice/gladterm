//! Window-level controls stay outside individual PTY views. Menu commands
//! follow the same input-method and draft checks as their keyboard shortcuts.
use super::{
    Action, Client, Close, Mode, Tabs,
    bars::reach_tab,
    pane_drag::Source,
    preview::{Popup, Which},
    titles::Header,
};
use crate::{
    BAR, Handoff,
    context_menu::Actions,
    i18n::{msg, tr},
    packages::Tips,
    platform::{
        shortcuts::words,
        window::{NATIVE_BUTTONS, NATIVE_BUTTONS_WIDTH, layout_button, zoom},
    },
    theme::{Color, Theme, ui_text},
    views::Batch,
};
use gladterm_control::{Action as Cmd, commands::tab::TabColor};
use gpui::{
    AccessibleAction, Context, Div, ExternalPaths, FocusHandle, FontWeight, KeyDownEvent,
    MouseButton, Pixels, Point, ResizeEdge, Role, ScrollHandle, SharedString, Stateful, Window,
    div, point, prelude::*, px, rgb, rgba,
};

pub(super) struct TabDrag(pub(super) u64);

struct TabPreview {
    title: SharedString,
    scroll: ScrollHandle,
    cursor: Point<Pixels>,
}

// Use the same scrolled, variable-width tab bounds for the marker and drop.
pub(super) fn insertion(scroll: &ScrollHandle, pointer: Point<Pixels>) -> Option<(usize, Pixels)> {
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
        let preview = super::pane_drag::drag_preview(self.title.clone(), self.cursor, cx);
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

struct Tip {
    text: SharedString,
    of: Of,
}

#[derive(Clone)]
enum Of {
    Window,
    /// A row of the menu that is open.
    Menu,
    /// With what GladTerm itself says instead.
    Plugin(SharedString),
}

impl Render for Tip {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = match (&self.of, crate::packages::tips(w, cx)) {
            (Of::Plugin(_), Tips::None) => None,
            (Of::Plugin(own), Tips::Own) => Some(own),
            _ => Some(&self.text),
        };
        let covered = !matches!(self.of, Of::Menu) && crate::context_menu::covers_tooltips(w, cx);
        let Some(text) = text.filter(|_| !covered).cloned() else {
            return div();
        };
        let theme = Theme::get(cx);
        let base = theme.toolbar.mix(theme.accent, 10);
        let prefs = cx.global::<crate::theme::Preferences>();
        div()
            .px_3()
            .py_2()
            .max_w(px(400.))
            .rounded_md()
            .shadow_md()
            .font(crate::fonts::Face::Interface.font(prefs))
            .text_size(ui_text(cx))
            .line_height(crate::theme::ui_text(cx) + px(4.))
            .bg(rgb(base.0))
            .text_color(rgb(base.ink(0xf0f6ff)))
            .child(text)
    }
}

pub(crate) fn tip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    tooltip(text.into(), Of::Window)
}

/// A tooltip with words of a plugin, and what to say instead over a terminal.
pub(crate) fn plugin_tip(
    text: SharedString,
    own: SharedString,
) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    tooltip(text, Of::Plugin(own))
}

/// A tooltip for a row of a menu, which hides the others.
pub(crate) fn menu_tip(
    text: SharedString,
) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    tooltip(text, Of::Menu)
}

fn tooltip(text: SharedString, of: Of) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    move |_, cx| {
        let (text, of) = (text.clone(), of.clone());
        cx.new(|_| Tip { text, of }).into()
    }
}

/// What fits on the Notifications button.
fn count_label(count: usize) -> SharedString {
    match count {
        ..100 => count.to_string().into(),
        _ => "99+".into(),
    }
}

/// A path in one line. The end of a long path matters most.
pub(crate) fn path_end(path: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis_start()
        .child(path.into())
}

/// A square icon button after the tabs.
pub(super) fn strip_button(id: &'static str, label: &'static str, cx: &gpui::App) -> Stateful<Div> {
    let theme = Theme::get(cx);
    let (hover, active) = (
        theme.toolbar.mix(theme.accent, 17),
        theme.toolbar.mix(theme.accent, 28),
    );
    crate::button::button(id, label)
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .hover(move |s| s.bg(rgb(hover.0)))
        .active(move |s| s.bg(rgb(active.0)))
        .on_any_mouse_down(|_, w, _| w.prevent_default())
}

fn button(cx: &gpui::App, label: &'static str, width: f32, selected: bool) -> Stateful<Div> {
    button_frame(cx, label, width, selected).child(tr(label))
}

fn button_frame(cx: &gpui::App, label: &'static str, width: f32, selected: bool) -> Stateful<Div> {
    let theme = Theme::get(cx);
    let hover = theme.toolbar.mix(theme.accent, 17);
    crate::button::button(label, tr(label))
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
        .text_size(ui_text(cx))
        .text_color(rgb(theme.toolbar.ink(0xc5d5e9)))
        .on_mouse_down(MouseButton::Left, |_, win, _| win.prevent_default())
        .when(selected, |s| {
            let accent = theme.accent;
            s.bg(rgb(accent.0)).text_color(rgb(accent.ink(0xffffff)))
        })
        .when(!selected, |s| {
            s.hover(|s| s.bg(rgb(hover.0)).text_color(rgb(hover.ink(0xffffff))))
                .active(|s| s.bg(rgb(theme.toolbar.mix(theme.accent, 28).0)))
        })
}

fn color_name(color: TabColor) -> &'static str {
    match color {
        TabColor::None => "None",
        TabColor::Red => "Red",
        TabColor::Yellow => "Yellow",
        TabColor::Green => "Green",
        TabColor::Blue => "Blue",
        TabColor::Purple => "Purple",
    }
}

fn command_title(action: Cmd) -> &'static str {
    if action == Cmd::Search {
        tr("Search")
    } else {
        tr(action.spec().title)
    }
}

// GPUI normally clicks a node's center. A scrolled tab can have
// its center over a different control outside the visible strip.
pub(super) fn target_tab(
    element: Stateful<Div>,
    action: Action,
    window: &Window,
    cx: &Context<Tabs>,
) -> Stateful<Div> {
    element.when(window.is_a11y_active(), |s| {
        let choose = cx.listener(|tabs, action: &Action, w, cx| {
            if tabs.view_menu.is_some() {
                tabs.dismiss_menu(w, cx);
            } else {
                tabs.choose_action(action.clone(), w, cx);
            }
        });
        s.on_a11y_action(AccessibleAction::Click, move |_, w, cx| {
            choose(&action, w, cx)
        })
    })
}

impl Tabs {
    pub(super) fn toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        self.title_drag.resume(window, cx, |s| &mut s.title_drag);
        let theme = Theme::get(cx);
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
            .font(crate::fonts::Face::Interface.current(cx))
            .text_size(ui_text(cx))
            .text_color(rgb(strip.ink(0xd9e2ef)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|tabs, event, w, cx| tabs.title_drag.press(event, w, cx)),
            );
        let mark = self
            .logo
            .render(super::welcome::Artwork::Mark, 24., window, cx);
        let logo = || {
            let label = tr("GladTerm settings");
            crate::button::button("settings", label)
                .tooltip(tip(label))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded_lg()
                .hover(|s| s.bg(rgb(hover.0)))
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(|this, _, w, cx| this.open_settings(Cmd::Settings, w, cx)))
                .child(mark)
        };
        let bar = {
            let client = self.active_page().map(|(_, client)| client);
            let bar = if client.is_some_and(|c| {
                matches!(c.read(cx).mode, Mode::Sending { .. } | Mode::Review { .. })
            }) {
                bar
            } else {
                bar.child(logo())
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
                                    .role(Role::Status)
                                    .aria_label(status.clone())
                                    .max_w(px(160.))
                                    .truncate()
                                    .text_color(rgb(strip.ink(0xc9d9ed)))
                                    .tooltip(tip(status.clone()))
                                    .child(status.clone()),
                            )
                        },
                    )
                    .when(
                        self.can_zoom() && window.viewport_size().width >= px(760.),
                        |bar| {
                            bar.child(
                                button(
                                    cx,
                                    if self.zoomed.is_some() {
                                        "Restore"
                                    } else {
                                        "Zoom"
                                    },
                                    68.,
                                    false,
                                )
                                .aria_toggled(self.zoomed.is_some().into())
                                .tooltip(tip(self.command_hint(Cmd::Zoom)))
                                .on_click(cx.listener(
                                    |t, _, w, cx| t.choose_action(Action::ZoomPane, w, cx),
                                )),
                            )
                        },
                    )
            };
            match client {
                Some(client) => client.update(cx, |page, cx| page.controls(bar, cx)),
                None => bar,
            }
        };
        let bar = bar.children(self.update_button(cx));
        let bar = window_buttons(
            bar,
            window,
            cx,
            cx.listener(|this, _, w, cx| {
                if this.should_close(w, cx) {
                    w.remove_window();
                }
            }),
        );
        self.top_bar(bar, cx)
    }
    fn command_hint(&self, action: Cmd) -> String {
        let title = command_title(action);
        let key = self.keys.label(action);
        if key.is_empty() {
            title.into()
        } else {
            format!("{title}    {key}")
        }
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

    fn drop_tab(&mut self, drag: &TabDrag, slot: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(from) = self.groups.iter().position(|g| g.tree.contains(drag.0)) {
            let to = slot - usize::from(slot > from);
            if from != to {
                self.choose_action(Action::MoveTab(from, to), w, cx);
            }
        }
    }

    fn tab_button(
        &self,
        index: usize,
        width: Pixels,
        visible: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let compact = width < px(85.);
        let group = &self.groups[index];
        let id = group.selected;
        let badge = if visible
            && crate::packages::offers_tab(f32::from(width), cx)
            && let Some(page) = self.terminal_in(id)
        {
            crate::packages::tab(
                f32::from(width),
                page.downgrade().into(),
                |cx| self.about_terminal(id, page.read(cx)),
                cx,
            )
        } else {
            None
        };
        let theme = Theme::get(cx);
        let drop_bg = theme.toolbar.mix(theme.accent, 30);
        let header = self.view_header(id, cx);
        let selected = index == self.group;
        let select = self.group_action(index);
        let title = if selected {
            self.events
                .as_ref()
                .and_then(|e| e.labels.tab_title.clone())
        } else {
            None
        };
        let title = SharedString::from(title.unwrap_or_else(|| header.tab_title(group)));
        let surface = if !selected {
            theme.tab
        } else if matches!(header, Header::Terminal(page) if page.in_chat()) {
            theme.chat
        } else {
            theme.background
        };
        let mark = surface.tab_mark(group.color);
        let surface = mark.map_or(surface, |mark| surface.mix(mark, 14));
        // The sliver of a scrolled tab must remain a safe target for switching.
        let clipped = self
            .scroll
            .bounds_for_item(index)
            .is_some_and(|b| b.left() + self.scroll.offset().x < self.scroll.bounds().left());
        let alert = if let Header::Terminal(client) = &header {
            self.state_of(client).filter(|s| {
                matches!(
                    s,
                    crate::overview::State::Blocked
                        | crate::overview::State::Approval
                        | crate::overview::State::Working
                        | crate::overview::State::Failed
                        | crate::overview::State::Completed
                )
            })
        } else {
            None
        };
        let content = div()
            .flex()
            .items_center()
            .min_w_0()
            .when(!compact, |s| s.flex_1())
            .child(
                header
                    .tab_mark(group)
                    .when(!compact, |s| s.mr_2())
                    .when(selected, |s| s.text_color(rgb(theme.ui().link))),
            )
            .when(!compact, |s| {
                s.child(div().flex_1().min_w_0().truncate().child(title.clone()))
            });
        let page = self.terminal_in(id).filter(|_| visible && !compact);
        let content = if let Some(page) = page {
            crate::packages::part(
                crate::packages::Place::TabContent,
                (f32::from(width) - 60., 42.),
                page.downgrade().into(),
                |cx| self.about_terminal(id, page.read(cx)),
                content,
                cx,
            )
        } else {
            content.into_any_element()
        };
        let theme = Theme::get(cx);
        // A reader hears what the dot and the line below the title show.
        let about: Vec<_> = [
            alert.map(|state| super::activity_badge(state, theme.ui()).0),
            mark.map(|_| tr(color_name(group.color))),
        ]
        .into_iter()
        .flatten()
        .collect();
        div()
            .id(("session", id))
            .role(Role::Tab)
            .aria_label(title.clone())
            .aria_selected(selected)
            .aria_position_in_set(index)
            .when(!about.is_empty(), |s| s.aria_description(about.join(" · ")))
            .map(|s| target_tab(s, select.clone(), window, cx))
            .when(self.view_menu.is_none(), |s| {
                let title = title.clone();
                let page = self.pages.iter().find(|(key, _)| *key == id);
                let page = page.map(|(_, page)| page.downgrade());
                s.tooltip(move |w, cx| {
                    let page = page.as_ref().and_then(|page| page.upgrade());
                    let title = page.map_or_else(
                        || title.to_string(),
                        |page| page.read(cx).place_title(&title),
                    );
                    tip(msg(
                        "{}    ·    Right-click for options    ·    Middle-click to close",
                        &[&title],
                    ))(w, cx)
                })
            })
            // The answer is there before the tooltip.
            .on_hover(cx.listener(move |tabs, inside: &bool, _, cx| {
                if *inside {
                    tabs.learn_sessions(&[id].into(), cx);
                }
            }))
            .relative()
            .flex()
            .items_center()
            .h(px(42.))
            .w_full()
            .rounded_t(px(10.))
            .when(compact, |s| s.justify_center())
            .when(!compact, |s| s.pl(px(13.)).pr(px(8.)))
            .text_color(rgb(surface.ink(0xb4c6de)))
            .bg(rgb(surface.0))
            .when_some(mark, |s, mark| {
                s.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left(px(10.))
                        .right(px(10.))
                        .h(px(3.))
                        .rounded_full()
                        .bg(rgb(mark.0)),
                )
            })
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
            .drag_over::<Source>(move |s, _, _, _| s.bg(rgb(drop_bg.0)))
            .on_drop(cx.listener(move |tabs, source: &Source, w, cx| {
                tabs.place_view(source.clone(), Some(id), None, w, cx);
            }))
            .map(|s| {
                let scroll = self.scroll.clone();
                let title = title.clone();
                s.on_drag(TabDrag(id), move |_, cursor, w, cx| {
                    cx.set_global(super::pane_drag::WorkspaceDrag(Some(
                        w.window_handle().window_id(),
                    )));
                    cx.new(|cx| {
                        super::cross_window::clear_on_release(cx);
                        TabPreview {
                            title: title.clone(),
                            scroll: scroll.clone(),
                            cursor,
                        }
                    })
                })
                .external_drag_payload::<TabDrag>(|drag, w, cx| {
                    super::cross_window::start(Source::View(drag.0), true, w, cx)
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
                    select.clone()
                };
                this.choose_action(action, w, cx);
            }))
            .child(content)
            .when_some(alert.filter(|_| !compact), |s, state| {
                let (label, color) = super::activity_badge(state, theme.ui());
                s.child(
                    div()
                        .id(("program-state", id))
                        .flex_none()
                        .tooltip(tip(label))
                        .text_color(rgb(color))
                        .child(crate::icon!("circle-fill", 8.)),
                )
            })
            .children(badge)
            .when(width >= px(100.) && (selected || !clipped), |s| {
                s.child(
                    button_frame(cx, "Close tab", 22., false)
                        .child(crate::icon!("x", 14.))
                        .aria_description(title)
                        .map(|s| target_tab(s, Action::Close(Close::Tab(index)), window, cx))
                        .tooltip(tip(tr("Close tab")))
                        .h(px(22.))
                        .text_color(rgb(surface.ink(0xb4c6de)))
                        .on_mouse_down(MouseButton::Left, |_, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.choose_action(Action::Close(Close::Tab(index)), w, cx);
                        })),
                )
            })
    }

    fn tab_strip(&self, window: &Window, cx: &Context<Self>) -> Div {
        let theme = Theme::get(cx);
        let drop_bg = theme.toolbar.mix(theme.accent, 30);
        let moving =
            super::pane_drag::moving(window, cx) || cx.has_active_drag() && self.incoming.is_some();
        let accent = theme.accent;
        let on_accent = theme.ui().on_accent;
        let mut row = div()
            .id("tabs")
            .role(Role::TabList)
            .aria_label(tr("Tabs"))
            .aria_size_of_set(self.groups.len())
            .min_w_0()
            .flex()
            .h_full()
            .items_end()
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .on_drop(cx.listener(|this, drag: &TabDrag, w, cx| {
                if let Some((slot, _)) = insertion(&this.scroll, w.mouse_position()) {
                    this.drop_tab(drag, slot, w, cx);
                }
            }))
            .gap(px(3.));
        // The active tab keeps its title. In a narrow window it gives way, so
        // that its close button stays inside the strip.
        let active_min = if window.viewport_size().width < px(700.) {
            110.
        } else {
            150.
        };
        // GPUI needs all tab bounds for scrolling and drag insertion. Only
        // build labels, hit targets and icons inside the actual clip region.
        for (index, group) in self.groups.iter().enumerate() {
            let header = self.view_header(group.selected, cx);
            let wide = group.name.is_some()
                || matches!(header, Header::Terminal(page) if page.chat.is_some() || page.route.host().is_some());
            let owner = cx.entity();
            let id = group.selected;
            let scroll = self.scroll.clone();
            row = row.child(
                gpui::canvas(
                    move |bounds, w, cx| {
                        let visible = w.content_mask().bounds.intersects(&bounds);
                        if !w.is_a11y_active() && !crate::button::reaching() && !visible {
                            return None;
                        }
                        let tab = owner.update(cx, |tabs, cx| {
                            tabs.tab_button(index, bounds.size.width, visible, w, cx)
                        });
                        let mut tab = reach_tab(tab, ("tab-stop", id), index, &scroll, w, cx)
                            .into_any_element();
                        tab.prepaint_as_root(
                            bounds.origin,
                            bounds.size.map(gpui::AvailableSpace::Definite),
                            w,
                            cx,
                        );
                        Some(tab)
                    },
                    |_, tab, w, cx| {
                        if let Some(mut tab) = tab {
                            tab.paint(w, cx);
                        }
                    },
                )
                .min_w(px(if index == self.group { active_min } else { 40. }))
                .h(px(42.))
                .w(px(if wide { 186. } else { 150. })),
            );
        }
        let tab_button = |cmd: Cmd, icon: gpui::Svg, action: Action| {
            strip_button(cmd.id(), command_title(cmd), cx)
                .when(window.is_a11y_active(), |s| {
                    let shortcut = self.keys.label(cmd);
                    s.when(!shortcut.is_empty(), |s| {
                        s.aria_keyshortcuts(words(shortcut))
                    })
                })
                .on_click(
                    cx.listener(move |tabs, _, w, cx| tabs.choose_action(action.clone(), w, cx)),
                )
                .child(icon.text_color(rgb(theme.toolbar.ink(0xc5d5e9))))
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .h_full()
            .items_center()
            .gap_1()
            .on_drop(cx.listener(|tabs, source: &Source, w, cx| {
                tabs.place_view(source.clone(), None, None, w, cx);
            }))
            .child(row)
            .when(moving, |s| {
                let target = |id: &'static str, label: &'static str| {
                    div()
                        .id(id)
                        .flex_none()
                        .max_w(gpui::relative(0.46))
                        .h(px(34.))
                        .px_2()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(theme.accent.0))
                        .bg(rgb(drop_bg.0))
                        .text_color(rgb(drop_bg.ink(0xffffff)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .drag_over::<TabDrag>(move |s, _, _, _| {
                            s.bg(rgb(accent.0)).text_color(rgb(on_accent))
                        })
                        .drag_over::<Source>(move |s, _, _, _| {
                            s.bg(rgb(accent.0)).text_color(rgb(on_accent))
                        })
                        .drag_over::<ExternalPaths>(move |s, _, _, _| {
                            s.bg(rgb(accent.0)).text_color(rgb(on_accent))
                        })
                        .drag_over::<Batch>(move |s, _, _, _| {
                            s.bg(rgb(accent.0)).text_color(rgb(on_accent))
                        })
                        .child(div().truncate().child(tr(label)))
                };
                let new_tab = Self::take_files_at(target("new-tab-drop", "New tab"), false, cx);
                let new_window = target("new-window-drop", "New window");
                s.child(new_tab.on_drop(cx.listener(|tabs, drag: &TabDrag, w, cx| {
                    cx.stop_propagation();
                    tabs.drop_tab(drag, tabs.groups.len(), w, cx);
                })))
                .child(
                    Self::take_files_at(new_window, true, cx)
                        .on_drop(cx.listener(|tabs, drag: &TabDrag, w, cx| {
                            cx.stop_propagation();
                            tabs.detach_window(Source::View(drag.0), true, w, cx);
                        }))
                        .on_drop(cx.listener(|tabs, src: &Source, w, cx| {
                            cx.stop_propagation();
                            tabs.detach_window(src.clone(), false, w, cx);
                        })),
                )
            })
            .when(!moving, |s| {
                s.child(
                    tab_button(Cmd::NewTab, crate::icons::plus(), Action::Open)
                        .drag_over::<Source>(move |s, _, _, _| s.bg(rgb(drop_bg.0)))
                        .on_hover(cx.listener(|tabs, over, w, cx| {
                            tabs.hover_launcher(false, false, over, w, cx)
                        })),
                )
                .child(
                    strip_button("new-pane", tr("New pane"), cx)
                        .child(
                            crate::icon!("panel-left", 22.)
                                .text_color(rgb(theme.toolbar.ink(0xc5d5e9))),
                        )
                        .on_hover(cx.listener(|tabs, over, w, cx| {
                            tabs.hover_launcher(true, false, over, w, cx)
                        }))
                        .on_click(cx.listener(|tabs, _, w, cx| tabs.add_sidebar(w, cx))),
                )
            })
            .when(!moving, |s| {
                s.child(
                    tab_button(
                        Cmd::Search,
                        crate::icons::search(),
                        Action::Run(Cmd::Search),
                    )
                    .on_hover(
                        cx.listener(|t, over, w, cx| t.hover_launcher(false, true, over, w, cx)),
                    ),
                )
                .child(self.tools_button(window, cx))
                .child(self.notifications_button(window, cx))
            })
            .child(div().flex_none().w(px(12.)))
            .when(!moving && window.viewport_size().width >= px(1050.), |s| {
                s.children(crate::packages::toolbar(
                    cx.weak_entity().into(),
                    || self.seen_beside(cx),
                    cx,
                ))
            })
    }

    /// The number lies over a corner that leaves the bell in sight. It grows to
    /// the right, into the space before the window buttons.
    fn notifications_button(&self, window: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let theme = Theme::get(cx);
        let unread = self.notification_count();
        let label = match unread {
            0 => tr("Notifications").to_owned(),
            n => format!("{} ({n})", tr("Unread notifications")),
        };
        // The yellow alone would fade on a light title bar.
        let edge = match theme.toolbar.is_light() {
            true => 0x8a5300,
            false => theme.toolbar.0,
        };
        let button = strip_button("notifications", tr("Notifications"), cx)
            .aria_label(label)
            .relative()
            .child(self.bell.track());
        self.popup_button(Which::Notifications, button, window, cx)
            .child(
                match unread {
                    0 => crate::icon!("bell", 20.),
                    _ => crate::icon!("bell-ring", 20.),
                }
                .text_color(rgb(theme.toolbar.ink(0xc5d5e9))),
            )
            .when(unread > 0, |s| {
                s.child(
                    div()
                        .absolute()
                        .top(px(-3.))
                        .left(px(19.))
                        .h(px(14.))
                        .min_w(px(14.))
                        .px(px(2.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(edge))
                        .bg(rgb(0xffbb65))
                        .text_color(rgb(0x241900))
                        .text_size(px(10.))
                        .line_height(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(count_label(unread)),
                )
            })
    }

    pub(super) fn choose_action(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        if self.tool_composing(cx) {
            return;
        }
        self.close_launcher(w, cx);
        let Some((_, client)) = self.active_page() else {
            return self.perform_action(action, w, cx);
        };
        client.update(cx, |page, cx| {
            page.request(Handoff::Tab(action), w, cx);
        });
    }
}

impl Client {
    fn controls(&self, bar: Div, cx: &Context<Self>) -> Div {
        let theme = Theme::get(cx);
        if matches!(self.mode, Mode::Sending { .. }) {
            return bar.child(div().flex_1().child(gpui::text!(tr("Pasting…"))));
        }
        if let Mode::Review { preview, paste, .. } = &self.mode {
            return bar
                .child(
                    div()
                        .flex_none()
                        .text_color(rgb(theme.ui().link))
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(tr("Paste"))
                        .child(crate::icon!("arrow-right", 15.)),
                )
                .child(
                    div()
                        .id("paste-preview")
                        .flex_1()
                        .min_w_0()
                        .max_h(px(48.))
                        .overflow_y_scroll()
                        .font(crate::fonts::Face::Terminal.current(cx))
                        .text_size(crate::theme::terminal_text(cx))
                        .line_height(crate::theme::terminal_text(cx) + px(5.))
                        .whitespace_normal()
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .child(gpui::text!(preview.clone())),
                )
                .child(
                    button(cx, "Cancel", 90., false)
                        .when(!paste, |s| crate::button::ring(s, cx))
                        .on_click(cx.listener(|this, _, w, cx| this.show_grid(w, cx))),
                )
                .child(
                    button(cx, "Paste once", 112., true)
                        .when(*paste, |s| crate::button::ring(s, cx))
                        .on_click(cx.listener(|this, _, w, cx| this.confirm(w, cx))),
                );
        }
        let reading = matches!(self.mode, Mode::Chat(_));
        let bar = bar.when(self.conversation.hidden_draft(cx).is_some(), |bar| {
            bar.child(button(cx, "Copy draft", 94., false).on_click(cx.listener(
                |this, _, _, cx| {
                    if let Some(text) = this.conversation.hidden_draft(cx) {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_owned()));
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
        let mode = |name, icon, selected: bool| {
            crate::button::mode(name, icon, 32., selected, cx).aria_toggled(selected.into())
        };
        // A conversation over ACP has no program in its terminal to switch to.
        let acp = self.is_acp_chat();
        let switches = self.feed.is_some() && !acp && (reading || !self.chat_off(cx));
        let chat = include_bytes!("../../../assets/chat.svg");
        let terminal = include_bytes!("../../../assets/terminal.svg");
        bar.when(self.view.watching(), |bar| {
            bar.child(
                button(cx, "Take control", 118., false)
                    .text_color(rgb(theme.toolbar.ink(0xffd69a)))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.request(Handoff::Tab(Action::Access), w, cx)
                    })),
            )
        })
        .when(
            acp && !reading && !matches!(self.mode, Mode::Sleeping),
            |bar| {
                bar.child(
                    button_frame(cx, "Return to Chat", 126., false)
                        .gap_1()
                        .child(crate::icons::symbol("chat", chat, 18.))
                        .child(tr("Return to Chat"))
                        .on_click(cx.listener(|this, _, w, cx| this.request(Handoff::Chat, w, cx))),
                )
            },
        )
        .when(switches, |bar| {
            bar.child(
                crate::button::switch(3., cx)
                    .child(
                        mode(
                            "Chat mode",
                            crate::icons::symbol("chat", chat, 20.),
                            reading,
                        )
                        .on_click(cx.listener(|this, _, w, cx| this.request(Handoff::Chat, w, cx))),
                    )
                    .child(
                        mode(
                            "Terminal mode",
                            crate::icons::symbol("terminal", terminal, 20.),
                            !reading,
                        )
                        .on_click(cx.listener(|page, _, w, cx| page.show_grid(w, cx))),
                    ),
            )
        })
    }
}

pub(super) enum Content {
    Actions(Actions<Handoff>),
    Popup(Popup),
    Update(super::updates::Details),
}

pub(super) struct ViewMenu {
    pub(super) content: Content,
    previous_focus: FocusHandle,
    pub(super) focus: FocusHandle,
}

impl Tabs {
    pub(super) fn dock_menu(
        &mut self,
        side: super::docks::Side,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut menu = Actions::new(position, vec![]);
        for to in super::docks::EDGES.into_iter().filter(|to| *to != side) {
            let action = Handoff::Tab(Action::MoveDock(side, to));
            menu.push(tr(to.label()), "", Some(action));
        }
        self.show_menu(menu, w, cx);
    }

    fn tab_menu(
        &mut self,
        index: usize,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.groups.len() {
            return; // The old frame still shows a closed tab.
        }
        let mut menu = Actions::new(position, vec![]);
        let shortcut = |cmd| {
            if index == self.group {
                self.keys.label(cmd)
            } else {
                String::new()
            }
        };
        menu.push(
            tr("Rename tab"),
            shortcut(Cmd::Rename),
            Some(Handoff::Tab(Action::RenameTab(index))),
        );
        menu.submenu(tr("Tab color"), self.color_rows(index, position, cx));
        menu.push(
            tr("Duplicate tab"),
            shortcut(Cmd::DuplicateTab),
            self.can_duplicate(index)
                .then_some(Handoff::Tab(Action::DuplicateTab(index))),
        );
        // With nothing closed the row stays, so that people can find it.
        let reopen = self
            .command_unavailable(Cmd::ReopenTab, cx)
            .is_none()
            .then_some(Handoff::Tab(Action::Run(Cmd::ReopenTab)));
        menu.push(
            tr(Cmd::ReopenTab.spec().title),
            self.keys.label(Cmd::ReopenTab),
            reopen,
        );
        let page = self.terminal_in(self.groups[index].selected);
        let replacer = page.and_then(|page| {
            let part = crate::packages::Place::TabContent;
            crate::packages::replacer(part, page.entity_id(), cx)
        });
        if let Some(id) = replacer {
            let hint = msg("Plugin: {}", &[&id]);
            let off = Handoff::Tab(Action::PluginOff(Some(id)));
            menu.push(tr("Turn off this plugin"), hint, Some(off));
        }
        let mut add = |label: &'static str, key: String, action| {
            menu.push(tr(label), key, Some(Handoff::Tab(action)));
        };
        add(
            "Search",
            self.keys.label(Cmd::Search),
            Action::Run(Cmd::Search),
        );
        let selected = self.groups[index].selected;
        if self
            .tools
            .get(&selected)
            .is_some_and(|item| !matches!(item, super::docks::Item::Agent(..)))
        {
            for side in super::docks::EDGES {
                add(side.label(), String::new(), Action::Pin(selected, side));
            }
        }
        self.offer_rows(&mut menu, selected, cx);
        let close = |target| Some(Handoff::Tab(Action::Close(target)));
        menu.push(tr("Close tab"), "", close(Close::Tab(index)))
            .divider = true;
        if self
            .pages
            .iter()
            .any(|(key, _)| self.groups[index].tree.contains(*key))
        {
            menu.push(tr("Close tab and session"), "", close(Close::EndTab(index)))
                .danger = true;
        }
        if self.groups.len() > 1 {
            menu.push(tr("Close other tabs"), "", close(Close::Others(index)));
        }
        if index + 1 < self.groups.len() {
            menu.push(
                tr("Close tabs to the right"),
                "",
                close(Close::Right(index)),
            );
        }
        self.show_menu(menu, w, cx);
    }

    /// What only some terminals offer: ACP and the files of their host. The offers
    /// exist only in the active pane.
    fn offer_rows(&self, menu: &mut Actions<Handoff>, pane: u64, cx: &gpui::App) {
        let Some((_, page)) = self.pages.iter().find(|(key, _)| *key == pane) else {
            return;
        };
        let page = page.read(cx);
        let active = self.active_page().is_some_and(|(key, _)| *key == pane);
        if active && page.route.host().is_some() {
            let files = Cmd::HostFiles;
            let action = Handoff::Tab(Action::Run(files));
            menu.push(tr(files.spec().title), self.keys.label(files), Some(action));
        }
        let (cmd, action) = if page.offers_acp() {
            (Cmd::AcpChat, Action::ForegroundAcp)
        } else if page.is_acp_chat() {
            (Cmd::ConnectionLog, Action::ConnectionLog(pane))
        } else {
            return;
        };
        let title = tr(cmd.spec().title);
        menu.push(title, self.keys.label(cmd), Some(Handoff::Tab(action)));
    }

    fn color_rows(
        &self,
        index: usize,
        position: Point<Pixels>,
        cx: &gpui::App,
    ) -> Actions<Handoff> {
        let popup = Theme::get(cx).toolbar;
        let mut rows = Actions::new(position, vec![]);
        for color in TabColor::ALL {
            let action = Handoff::Tab(Action::ColorTab(index, color));
            let row = rows.push(tr(color_name(color)), "", Some(action));
            row.checked = self.groups[index].color == color;
            // A transparent dot keeps the labels in line.
            row.dot = Some(popup.tab_mark(color).map_or(rgba(0), |mark| rgb(mark.0)));
        }
        rows
    }

    /// The colors of the visible tab, below it.
    pub(super) fn color_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let strip = self.scroll.bounds();
        let left = self
            .scroll
            .bounds_for_item(self.group)
            .map_or(strip.left(), |tab| tab.left() + self.scroll.offset().x);
        let position = point(left.max(strip.left()), px(BAR));
        let rows = self.color_rows(self.group, position, cx);
        self.show_menu(rows, w, cx);
    }

    pub(super) fn pane_menu(
        &mut self,
        id: u64,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut menu = Actions::new(position, vec![]);
        self.offer_rows(&mut menu, id, cx);
        let label = if self.tools.contains_key(&id) {
            "Close view"
        } else {
            "Close pane"
        };
        let close = Handoff::Tab(Action::Close(Close::Pane(id)));
        menu.push(tr(label), "", Some(close));
        self.show_menu(menu, w, cx);
    }

    /// The menu of everything that a plugin draws.
    pub(crate) fn plugin_menu(
        &mut self,
        id: String,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut menu = Actions::new(position, vec![]);
        let off = Handoff::Tab(Action::PluginOff(Some(id)));
        menu.push(tr("Turn off this plugin"), "", Some(off));
        self.show_menu(menu, w, cx);
    }

    pub(super) fn show_menu(
        &mut self,
        mut actions: Actions<Handoff>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        actions.width = crate::theme::ui_width(cx, 318.).into();
        self.show_content(Content::Actions(actions), w, cx);
    }

    pub(super) fn show_content(
        &mut self,
        content: Content,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tool_composing(cx) {
            return;
        }
        if let Some((_, client)) = self.active_page()
            && client.read(cx).composing(cx)
        {
            return client.update(cx, |page, cx| page.status(crate::COMPOSING, cx));
        }
        self.close_launcher(w, cx);
        let previous_focus =
            crate::button::keyboard(w, cx).unwrap_or_else(|| self.panel_focus.clone());
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        self.view_menu = Some(ViewMenu {
            content,
            previous_focus,
            focus,
        });
        cx.notify();
    }

    pub(super) fn dismiss_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.view_menu.take() {
            if let Content::Popup(popup) = &menu.content {
                self.popup_dismissed(popup, w);
            }
            if menu.focus.is_focused(w) {
                self.refocus(Some(menu.previous_focus), w, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn menu_action(
        &mut self,
        target: Handoff,
        keyboard: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_menu(w, cx);
        if let Some((_, client)) = self.active_page() {
            client.update(cx, |page, cx| {
                if keyboard {
                    page.keyboard_switch(target, w, cx)
                } else {
                    page.request(target, w, cx)
                }
            });
        } else if let Handoff::Tab(action) = target {
            self.perform_action(action, w, cx);
        }
    }

    fn view_menu_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.prevent_default();
        cx.stop_propagation();
        let Some(menu) = &mut self.view_menu else {
            return;
        };
        let actions = match &mut menu.content {
            Content::Actions(actions) => actions,
            Content::Popup(Popup::Tools(_)) => return self.tools_key(event, w, cx),
            Content::Popup(Popup::Notifications(_)) => {
                return self.notifications_key(event, w, cx);
            }
            Content::Update(_) => return self.update_key(event, w, cx),
        };
        match actions.key(event) {
            Some(Some(target)) => self.menu_action(target, true, w, cx),
            Some(None) => self.dismiss_menu(w, cx),
            None => cx.notify(),
        }
    }

    pub(super) fn render_view_menu(&self, menu: &ViewMenu, w: &Window, cx: &Context<Self>) -> Div {
        // Keep clicks outside the popup and unbound keys away from the PTY.
        div()
            .absolute()
            .inset_0()
            .occlude()
            // The others take the focus themselves, so that readers follow the
            // selected row.
            .when(
                matches!(
                    menu.content,
                    Content::Update(_) | Content::Popup(Popup::Tools(_))
                ),
                |s| s.track_focus(&menu.focus),
            )
            .capture_key_down(cx.listener(|tabs, e, w, cx| {
                tabs.view_menu_key(e, w, cx);
                // The key that closed the menu can still be held.
                tabs.swallow_held |= tabs.view_menu.is_none();
            }))
            .on_any_mouse_down(cx.listener(|this, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                this.dismiss_menu(w, cx);
            }))
            .map(|s| match &menu.content {
                Content::Popup(popup) => {
                    s.child(self.render_popup(popup, Some(&menu.focus), w, cx))
                }
                Content::Update(details) => s.child(self.render_update(details, cx)),
                Content::Actions(actions) => s.child(actions.render_focused(
                    Some(&menu.focus),
                    cx,
                    |tabs, target, w, cx| match target {
                        Some(target) => tabs.menu_action(target, false, w, cx),
                        None => tabs.dismiss_menu(w, cx),
                    },
                )),
            })
    }
}

/// How far the resize handles reach into a window. They lie above its content.
pub(crate) fn edge_width(window: &Window) -> Pixels {
    let none = window.is_fullscreen()
        || window.is_maximized()
        || matches!(window.window_decorations(), gpui::Decorations::Server);
    px(if none { 0. } else { 4. })
}

// With client-side decorations, the application draws the border and the
// compositor needs a resize request from it. Keep the hit targets in the
// window's outer padding.
pub(super) fn window_edges(window: &Window, cx: &gpui::App) -> Vec<Div> {
    use ResizeEdge::*;
    let edge = edge_width(window);
    if edge == px(0.) {
        return vec![];
    }
    let handle = |side| {
        div()
            .absolute()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                w.start_window_resize(side);
            })
    };
    vec![
        div()
            .absolute()
            .inset_0()
            .border_1()
            .border_color(rgb(Theme::get(cx).divider().0)),
        handle(Top).top_0().w_full().h(edge).cursor_ns_resize(),
        handle(Bottom)
            .bottom_0()
            .w_full()
            .h(edge)
            .cursor_ns_resize(),
        handle(Left).left_0().h_full().w(edge).cursor_ew_resize(),
        handle(Right).right_0().h_full().w(edge).cursor_ew_resize(),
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
            .cursor_nwse_resize(),
    ]
}

pub(super) fn window_buttons(
    content: Div,
    window: &Window,
    cx: &gpui::App,
    close: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let bar = |bar: Div| {
        bar.id("titlebar")
            .role(Role::TitleBar)
            .aria_label("GladTerm")
    };
    if NATIVE_BUTTONS {
        // They move out of the way in full screen.
        return bar(content
            .pr(px(8.))
            .when(!window.is_fullscreen(), |bar| bar.pl(NATIVE_BUTTONS_WIDTH)));
    }
    let theme = Theme::get(cx);
    let strip = theme.toolbar;
    let hover = strip.mix(theme.accent, 17);
    let control = |name: &'static str, icon: gpui::Div, label: &'static str| {
        let over = if name == "close" {
            Color(0xc43e52)
        } else {
            hover
        };
        // The system has keys for these.
        crate::button::out_of_reach(|| crate::button::button(name, label))
            // Windows shows its layouts here, and everybody knows its buttons.
            .when(!cfg!(windows), |b| b.tooltip(tip(label)))
            .w(px(38.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(strip.ink(0xc9d9ed)))
            .hover(|s| s.bg(rgb(over.0)).text_color(rgb(over.ink(0xffffff))))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .child(icon)
    };
    bar(content.child(
        div()
            .flex_none()
            .flex()
            .items_center()
            .h_full()
            .child(div().w(px(1.)).h(px(20.)).bg(rgb(hover.0)))
            .child(
                control("minimize", crate::icon!("minus", 17.), tr("Minimize"))
                    .on_click(|_, w, _| w.minimize_window()),
            )
            .child(
                layout_button(control(
                    "maximize",
                    if window.is_maximized() {
                        crate::icon!("copy", 15.)
                    } else {
                        crate::icon!("square", 15.)
                    },
                    if window.is_maximized() {
                        tr("Restore down")
                    } else {
                        tr("Maximize")
                    },
                ))
                .aria_toggled(window.is_maximized().into())
                .on_click(|_, w, cx| {
                    // Windows would otherwise do it once more.
                    cx.stop_propagation();
                    zoom(w);
                }),
            )
            .child(control("close", crate::icon!("x", 18.), tr("Close")).on_click(close)),
    ))
}

#[test]
fn the_notifications_button_counts_to_99() {
    let shown = [1, 9, 10, 99, 100, 128].map(count_label);
    assert_eq!(shown, ["1", "9", "10", "99", "99+", "99+"]);
}
