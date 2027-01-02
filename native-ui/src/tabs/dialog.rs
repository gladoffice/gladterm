//! Window-local modal prompts and draggable panels.
use super::{
    Tabs,
    palette::{Change, keycap, keycap_frame},
    preferences::button,
    search_window::SearchWindow,
    settings_window::SettingsWindow,
};
use crate::speech::Spoken;
use crate::{
    button::{keyboard, step},
    chat_view::Draft,
    fonts::Face,
    i18n::tr,
    platform::input::types_with_alt_gr,
    theme::{Preferences, Theme, ui_text},
};
use gpui::{
    AnyWindowHandle, App, Bounds, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, OperatingSystem, Pixels, Point, Role,
    ScrollHandle, Stateful, WeakEntity, Window, div, point, prelude::*, px, rgb, rgba,
};
use std::{cell::Cell, rc::Rc};

#[derive(Default, Clone)]
pub(crate) struct Motion(Rc<Cell<Position>>);

#[derive(Default, Clone, Copy)]
struct Position {
    offset: Point<Pixels>,
    start: Option<Point<Pixels>>,
    bounds: Bounds<Pixels>,
    /// A click began while this card was there.
    clicked: bool,
}

impl Position {
    fn clamp(&self, delta: Point<Pixels>, w: &Window) -> Point<Pixels> {
        let size = w.viewport_size();
        let limit_x = ((size.width - self.bounds.size.width) / 2. - px(6.)).max(px(0.));
        let limit_y = ((size.height - self.bounds.size.height) / 2. - px(6.)).max(px(0.));
        point(
            delta.x.clamp(-limit_x, limit_x),
            delta.y.clamp(-limit_y, limit_y),
        )
    }
}

impl Motion {
    pub(in crate::tabs) fn wrap<T: 'static>(
        &self,
        root: Stateful<Div>,
        card: Div,
        cx: &Context<T>,
    ) -> Stateful<Div> {
        let measure = self.clone();
        let drag = self.clone();
        let movement = self.clone();
        let release = self.clone();
        let first = self.clone();
        let offset = self.0.get().offset;
        let owner = cx.entity_id();
        let card = card
            .relative()
            .left(offset.x)
            .top(offset.y)
            .child(
                gpui::canvas(
                    move |bounds, w, _| {
                        let mut pos = measure.0.get();
                        pos.bounds = bounds;
                        let clamped = pos.clamp(pos.offset, w);
                        if clamped != pos.offset {
                            pos.offset = clamped;
                            w.on_next_frame(|w, _| w.refresh());
                        }
                        measure.0.set(pos);
                    },
                    move |_, _, w, _| {
                        // Lists inside the card occlude normal mouse-move handlers.
                        w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                            if phase != gpui::DispatchPhase::Capture {
                                return;
                            }
                            let mut pos = movement.0.get();
                            let Some(start) = pos.start else {
                                return;
                            };
                            if e.pressed_button == Some(MouseButton::Left) {
                                pos.offset = pos.clamp(e.position - start, w);
                                cx.notify(owner);
                                cx.stop_propagation();
                            } else {
                                pos.start = None;
                            }
                            movement.0.set(pos);
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_grab()
                    .text_color(rgb(Theme::get(cx).ui().muted))
                    .child(crate::icon!("grip-vertical", 14.)),
            )
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, w, _| {
                let mut pos = drag.0.get();
                if !w.default_prevented() && event.position.y < pos.bounds.top() + px(48.) {
                    pos.start = Some(event.position - pos.offset);
                    drag.0.set(pos);
                    w.prevent_default();
                }
            });
        root.child(card)
            // The card can come up under the pointer. The second half of a double
            // click on what was there before must not answer it unseen.
            .capture_any_mouse_down(move |e, w, cx| {
                let mut pos = first.0.get();
                pos.clicked |= e.click_count < 2;
                first.0.set(pos);
                if !pos.clicked {
                    w.prevent_default();
                    cx.stop_propagation();
                }
            })
            .capture_any_mouse_up(move |_, _, _| {
                let mut pos = release.0.get();
                pos.start = None;
                release.0.set(pos);
            })
    }
}
pub(crate) enum Prompt {
    Confirm {
        action: &'static str,
        warning: Option<String>,
    },
    /// Save, discard or stay, for unsaved work. The cell tells `submit` which of
    /// the first two it is.
    Save(Rc<Cell<bool>>),
    Input {
        action: &'static str,
        label: &'static str,
        value: String,
        select: usize,
    },
    /// Several controls. The fields among them share Enter, and the first one
    /// gets the keyboard.
    Form {
        action: &'static str,
        fields: Vec<Entity<Draft>>,
        view: gpui::AnyView,
    },
    /// Something to read, with a button to close it and what scrolls it.
    View(gpui::AnyView, ScrollHandle),
    /// A tool with its own buttons that stays open. The first field gets the
    /// keyboard. The button in the header switches the help inside the view.
    Tool {
        fields: Vec<Entity<Draft>>,
        view: gpui::AnyView,
        help: Rc<Cell<bool>>,
    },
    /// The keys of an action with their labels. After them comes a new key.
    Shortcut {
        keys: Vec<(String, String)>,
        selected: usize,
        change: Rc<Cell<Option<Change>>>,
        os: OperatingSystem,
    },
}

pub(crate) enum Outcome {
    Done,
    Pending,
}

type Submit =
    dyn Fn(Option<String>, WeakEntity<Dialog>, &mut Window, &mut App) -> anyhow::Result<Outcome>;

pub(crate) struct Dialog {
    parent: AnyWindowHandle,
    title: String,
    detail: String,
    prompt: Prompt,
    submit: Box<Submit>,
    focus: FocusHandle,
    input: Option<Entity<Draft>>,
    previous: Option<FocusHandle>,
    motion: Motion,
    scroll: ScrollHandle,
    /// The answer that Enter gives, from **Cancel** at 0 to the action.
    choice: usize,
    busy: bool,
    pub(super) error: Option<String>,
}

impl Dialog {
    fn install(dialog: Option<Entity<Self>>, w: &mut Window, cx: &mut App) {
        if let Some(parent) = w.root::<Tabs>().flatten() {
            parent.update(cx, |tabs, cx| {
                if dialog.is_none() && tabs.sessions.focus.is_focused(w) {
                    tabs.focus_sessions(w, cx);
                }
                tabs.dialog = dialog;
                cx.notify();
            });
        } else if let Some(parent) = w.root::<SettingsWindow>().flatten() {
            parent.update(cx, |s, cx| {
                s.dialog = dialog;
                cx.notify();
            });
        } else if let Some(parent) = w.root::<SearchWindow>().flatten() {
            parent.update(cx, |s, cx| {
                s.dialog = dialog;
                cx.notify();
            });
        }
    }

    pub(crate) fn open(
        title: impl Into<String>,
        detail: impl Into<String>,
        prompt: Prompt,
        w: &Window,
        cx: &mut App,
        submit: impl Fn(
            Option<String>,
            WeakEntity<Self>,
            &mut Window,
            &mut App,
        ) -> anyhow::Result<Outcome>
        + 'static,
    ) {
        let title = title.into();
        let detail = detail.into();
        w.defer(cx, move |w, cx| {
            let previous = keyboard(w, cx);
            let scroll = match &prompt {
                Prompt::View(_, scroll) => scroll.clone(),
                _ => ScrollHandle::new(),
            };
            let entity = cx.new(|cx| {
                let focus = cx.focus_handle();
                let input = if let Prompt::Input {
                    label,
                    value,
                    select,
                    ..
                } = &prompt
                {
                    Some(cx.new(|cx| {
                        let mut field = Draft::field(*label, *label, cx);
                        field.set_text(value.clone(), cx);
                        w.focus(&field.focus, cx);
                        field.select_prefix(*select, w, cx);
                        field
                    }))
                } else {
                    let first = match &prompt {
                        Prompt::Form { fields, .. } | Prompt::Tool { fields, .. } => fields.first(),
                        _ => None,
                    };
                    let first = first.map(|field| field.read(cx).focus.clone());
                    w.focus(first.as_ref().unwrap_or(&focus), cx);
                    None
                };
                let choice = match prompt {
                    Prompt::Save(_) => 2,
                    _ => 0,
                };
                Self {
                    parent: w.window_handle(),
                    previous,
                    title,
                    detail,
                    prompt,
                    submit: Box::new(submit),
                    focus,
                    input,
                    motion: Motion::default(),
                    scroll,
                    choice,
                    busy: false,
                    error: None,
                }
            });
            Self::install(Some(entity), w, cx);
        });
    }

    /// Whether a dialog has the window, which another one would replace.
    pub(crate) fn is_open(w: &Window, cx: &App) -> bool {
        let tabs = w.root::<Tabs>().flatten();
        tabs.is_some_and(|tabs| tabs.read(cx).dialog.is_some())
    }

    fn composing(&self, cx: &App) -> bool {
        let fields = match &self.prompt {
            Prompt::Form { fields, .. } | Prompt::Tool { fields, .. } => fields.as_slice(),
            _ => self.input.as_slice(),
        };
        let mut fields = fields.iter();
        fields.any(|field| field.read(cx).canceling_composition())
    }

    fn close(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.focus.contains_focused(w, cx) {
            if let Some(previous) = self.previous.as_ref().filter(|f| f.is_rendered(w)) {
                w.focus(previous, cx);
            } else if let Some(tabs) = w.root::<Tabs>().flatten() {
                w.defer(cx, move |w, cx| {
                    tabs.update(cx, |tabs, cx| tabs.refocus(None, w, cx));
                });
            }
        }
        Self::install(None, w, cx);
    }

    pub(crate) fn finish(handle: WeakEntity<Self>, result: Result<(), String>, cx: &mut App) {
        let _ = handle.update(cx, |dialog, cx| {
            dialog.busy = false;
            match result {
                Ok(()) => {
                    let parent = dialog.parent;
                    let this = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = parent.update(cx, |_, w, cx| {
                            let _ = this.update(cx, |dialog, cx| dialog.close(w, cx));
                        });
                    });
                }
                Err(message) => {
                    dialog.error = Some(message);
                    dialog.choice = 0;
                    cx.notify();
                }
            }
        });
    }

    fn change_keys(&mut self, new: Option<Change>, w: &mut Window, cx: &mut Context<Self>) {
        if let Prompt::Shortcut { change, .. } = &self.prompt
            && new.is_some()
        {
            change.set(new);
            self.accept(w, cx);
        }
    }

    /// Remove the selected key.
    fn remove_key(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Prompt::Shortcut { keys, selected, .. } = &self.prompt else {
            return;
        };
        let change = keys
            .get(*selected)
            .map(|(key, _)| Change::Remove(vec![key.clone()]));
        self.change_keys(change, w, cx);
    }

    fn accept(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.composing(cx) {
            return;
        }
        let value = self
            .input
            .as_ref()
            .map(|field| field.read(cx).text().to_owned());
        let handle = cx.weak_entity();
        self.error = None;
        match (self.submit)(value, handle, w, cx) {
            Ok(Outcome::Done) => self.close(w, cx),
            Ok(Outcome::Pending) => self.busy = true,
            Err(error) => {
                self.error = Some(format!("{error:#}"));
                self.choice = 0;
            }
        }
        cx.notify();
    }

    fn discard(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Prompt::Save(discard) = &self.prompt {
            discard.set(true);
            self.accept(w, cx);
        }
    }

    /// Read on with the keyboard.
    fn scroll(&self, key: &str, cx: &mut Context<Self>) {
        let line = ui_text(cx) + px(6.);
        let page = (self.scroll.bounds().size.height - line).max(line);
        let most = self.scroll.max_offset().y;
        let now = self.scroll.offset();
        let y = match key {
            "up" => now.y + line * 2.,
            "down" => now.y - line * 2.,
            "pageup" => now.y + page,
            "pagedown" => now.y - page,
            "home" => px(0.),
            "end" => -most,
            _ => return,
        };
        self.scroll.set_offset(point(now.x, y.clamp(-most, px(0.))));
        cx.notify();
    }

    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if !w.is_window_active() || self.composing(cx) {
            return;
        }
        let k = &e.keystroke;
        let plain = k.modifiers == Modifiers::default();
        let typing = match &self.prompt {
            Prompt::Form { fields, .. } | Prompt::Tool { fields, .. } => {
                let mut fields = fields.iter();
                fields.any(|field| field.read(cx).focus.is_focused(w))
            }
            _ => self.input.is_some(),
        };
        let reading = matches!(self.prompt, Prompt::View(..))
            && !matches!(k.key.as_str(), "enter" | "space" | "escape" | "tab");
        if self.busy
            || e.is_held && !reading && (!typing || matches!(k.key.as_str(), "enter" | "escape"))
        {
            // Held keys cannot accept a newly opened prompt.
        } else if k.key == "escape" {
            self.close(w, cx);
        } else if let Prompt::Shortcut {
            keys, selected, os, ..
        } = &mut self.prompt
        {
            let back = k.key == "left" || k.key == "tab" && k.modifiers.shift;
            if plain && matches!(k.key.as_str(), "left" | "right" | "tab")
                || k.key == "tab" && k.modifiers == Modifiers::shift()
            {
                let n = keys.len() + 1;
                *selected = (*selected + if back { n - 1 } else { 1 }) % n;
                self.error = None;
                cx.notify();
            } else if plain && k.key == "delete" {
                self.remove_key(w, cx);
            } else if plain && k.key == "backspace" {
                self.change_keys(Some(Change::Reset), w, cx);
            } else if types_with_alt_gr(e) {
                // As a shortcut this key would never arrive.
                self.error = Some(tr("Use Ctrl or Alt with a key.").into());
                cx.notify();
            } else {
                let new = k.unparse(*os);
                let change = match keys.get(*selected) {
                    Some((old, _)) => Change::Replace(old.clone(), new),
                    None => Change::Add(vec![new]),
                };
                self.change_keys(Some(change), w, cx);
            }
        } else if let Prompt::Tool { .. } = self.prompt {
            if k.key != "tab" {
                // Fields and buttons have their own keys.
                return;
            }
            step(k.modifiers.shift, w, cx);
        } else if self.input.is_some() {
            if k.key != "enter" || !plain {
                return;
            }
            self.accept(w, cx);
        } else if let Prompt::Form { .. } = self.prompt {
            if k.key == "tab" {
                step(k.modifiers.shift, w, cx);
            } else if k.key == "enter" && plain && (typing || self.focus.is_focused(w)) {
                self.accept(w, cx);
            } else {
                // Fields and buttons have their own keys.
                return;
            }
        } else if let Prompt::View(..) = self.prompt {
            let press = matches!(k.key.as_str(), "enter" | "space");
            if plain && press && !self.focus.is_focused(w) {
                // GPUI presses the button inside the view.
                return;
            }
            if plain && press {
                self.close(w, cx);
            } else if k.key == "tab" {
                step(k.modifiers.shift, w, cx);
            } else if plain {
                self.scroll(&k.key, cx);
            }
        } else if matches!(self.prompt, Prompt::Save(_))
            && k.key == "s"
            && k.modifiers == Modifiers::secondary_key(cx)
        {
            self.accept(w, cx);
        } else if plain || k.key == "tab" && k.modifiers == Modifiers::shift() {
            let last = match self.prompt {
                Prompt::Save(_) => 2,
                _ => 1,
            };
            match k.key.as_str() {
                "tab" | "left" | "right" => {
                    let back = k.key == "left" || k.modifiers.shift;
                    self.choice = (self.choice + if back { last } else { 1 }) % (last + 1);
                    cx.notify();
                }
                "enter" | "space" if self.choice == last => self.accept(w, cx),
                "enter" | "space" if self.choice == 0 => self.close(w, cx),
                "enter" | "space" => self.discard(w, cx),
                _ => {}
            }
        }
        w.prevent_default();
        cx.stop_propagation();
    }
}

impl Render for Dialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = Theme::get(cx).ui();
        let overlay = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .modal()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x050c184d))
            .p_3()
            .flex()
            .items_center()
            .justify_center()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default());
        let root = div()
            .flex()
            .flex_col()
            .p_5()
            .gap_3()
            .w(match self.prompt {
                Prompt::Tool { .. } => ui_text(cx) * 60.,
                _ => (ui_text(cx) * 34.).max(px(500.)),
            })
            .max_w_full()
            .max_h_full()
            .font(Face::Interface.font(cx.global::<Preferences>()))
            .text_size(ui_text(cx))
            .line_height(ui_text(cx) + px(6.))
            .text_color(rgb(ui.text))
            .bg(rgb(ui.panel))
            .rounded_xl()
            .shadow_lg()
            .border_1()
            .border_color(rgb(ui.border));
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_none()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .when_some(
                match &self.prompt {
                    Prompt::Tool { help, .. } => Some(help.clone()),
                    _ => None,
                },
                |s, help| {
                    s.child(crate::button::in_reach(cx, || {
                        crate::button::button("dialog-help", tr("Help"))
                            .rounded_md()
                            .p_1()
                            .aria_toggled(help.get().into())
                            .when(help.get(), |s| {
                                s.bg(rgb(ui.selected)).text_color(rgb(ui.link))
                            })
                            .hover(|s| s.bg(rgb(ui.hover)))
                            .tooltip(super::toolbar::tip(tr("Help")))
                            .child(crate::icon!("info", 16.))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                help.set(!help.get());
                                cx.notify();
                            }))
                    }))
                },
            )
            .child(
                crate::button::button("close-dialog", tr("Close"))
                    .rounded_md()
                    .p_1()
                    .hover(|s| s.bg(rgb(ui.hover)))
                    .child(crate::icon!("x", 16.))
                    .on_click(cx.listener(|d, _, w, cx| d.close(w, cx))),
            );
        if let Prompt::Tool { view, .. } = &self.prompt {
            let detail = div().flex_none().truncate().text_color(rgb(ui.muted));
            let card = root
                .child(header)
                .child(detail.child(crate::speech::text(self.detail.clone())))
                .child(view.clone());
            return self.motion.wrap(overlay, card, cx);
        }
        let mut content = div()
            .id("dialog-content")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .text_color(rgb(ui.muted))
                    .child(crate::speech::text(self.detail.clone())),
            );
        let mut buttons = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap_2()
            .flex_wrap();
        let choices = matches!(self.prompt, Prompt::Confirm { .. } | Prompt::Save(_));
        // The dialog keeps the keyboard, and readers follow the answer of Enter.
        let answer = |button: Stateful<Div>, chosen: bool, ring: u32| {
            button
                .py_1()
                .border_2()
                .border_color(if chosen { rgb(ring) } else { rgba(0) })
                .when(chosen, |s| s.aria_active_descendant())
        };
        let cancel = button(cx, ui, tr("Cancel"));
        let cancel = answer(cancel, choices && self.choice == 0, ui.link)
            .on_click(cx.listener(|d, _, w, cx| d.close(w, cx)));
        if let Prompt::Shortcut { keys, selected, .. } = &self.prompt {
            // The last place is a new key. Without keys it is the only one.
            let caps = keys.iter().map(|(_, label)| label.clone());
            let caps = caps.chain([String::new()]).enumerate().map(|(i, label)| {
                let spoken = if label.is_empty() {
                    tr("Add key").to_owned()
                } else {
                    label.clone()
                };
                let cap = if label.is_empty() && !keys.is_empty() {
                    keycap_frame(cx, ui, i == *selected).child(crate::icon!("plus", 16.))
                } else {
                    keycap(cx, ui, label, i == *selected)
                };
                crate::button::button(("key", i), spoken.clone())
                    .aria_selected(i == *selected)
                    .when(i == *selected, |s| s.aria_active_descendant())
                    .tooltip(super::toolbar::tip(spoken))
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                    .on_click(cx.listener(move |d, _, _, cx| {
                        if let Prompt::Shortcut { selected, .. } = &mut d.prompt {
                            *selected = i;
                            cx.notify();
                        }
                    }))
                    .child(cap.px_4().py_2())
            });
            content = content.child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .my_3()
                    .children(caps),
            );
            buttons =
                buttons
                    .child(
                        button(cx, ui, tr("Remove"))
                            .on_click(cx.listener(|d, _, w, cx| d.remove_key(w, cx))),
                    )
                    .child(button(cx, ui, tr("Reset")).on_click(
                        cx.listener(|d, _, w, cx| d.change_keys(Some(Change::Reset), w, cx)),
                    ))
                    .child(cancel);
        } else if let Prompt::View(view, _) = &self.prompt {
            content = content.child(div().mt_3().pr_3().child(view.clone()));
            buttons = buttons.child(
                button(cx, ui, tr("Close")).on_click(cx.listener(|d, _, w, cx| d.close(w, cx))),
            );
        } else {
            let mut discard = None;
            let action = match &self.prompt {
                Prompt::Confirm {
                    action, warning, ..
                } => {
                    if let Some(warning) = warning {
                        content = content.child(
                            div()
                                .mt_2()
                                .text_color(rgb(ui.warning))
                                .child(crate::speech::text(warning.clone())),
                        );
                    }
                    action
                }
                Prompt::Save(_) => {
                    let button = button(cx, ui, tr("Discard")).text_color(rgb(ui.error));
                    discard = Some(
                        answer(button, self.choice == 1, ui.link)
                            .on_click(cx.listener(|d, _, w, cx| d.discard(w, cx))),
                    );
                    tr("Save")
                }
                Prompt::Input { action, .. } => {
                    content = content.child(div().mt_3().child(self.input.clone().unwrap()));
                    action
                }
                Prompt::Form { action, view, .. } => {
                    content = content.child(div().mt_3().child(view.clone()));
                    action
                }
                Prompt::View(..) | Prompt::Tool { .. } | Prompt::Shortcut { .. } => {
                    unreachable!()
                }
            };
            let chosen = self.choice > usize::from(discard.is_some());
            let action = super::preferences::primary_button(cx, ui, action);
            buttons = buttons.child(cancel).children(discard).child(
                answer(action, chosen, ui.text)
                    .when(self.busy, crate::button::disabled)
                    .on_click(cx.listener(|d, _, w, cx| d.accept(w, cx))),
            );
        }
        let card = root
            .child(header)
            .child(content)
            .children(crate::scrollbar::vertical(&self.scroll, cx))
            .when_some(self.error.clone(), |s, error| {
                s.child(
                    div()
                        .id("dialog-error")
                        .text_color(rgb(ui.error))
                        .max_h(ui_text(cx) * 4.)
                        .overflow_y_scroll()
                        .child(crate::speech::news(error)),
                )
            })
            .child(buttons.when(self.busy, |s| s.opacity(0.5)));
        self.motion.wrap(overlay, card, cx)
    }
}
