//! What every button shares: an identity, a role, a spoken label and a pointer.
//! Callers own size, colors and whether a press may take keyboard focus.
use crate::{
    platform::shortcuts::words,
    theme::{Theme, UiColors},
};
use gpui::{
    AccessibleAction, App, BoxShadow, ClickEvent, Div, ElementId, FocusHandle, Global, MouseButton,
    Pixels, Point, Rgba, Role, SharedString, Stateful, Window, WindowId, div, prelude::*, px, rgb,
};
use std::{cell::Cell, collections::HashMap, rc::Rc, time::Duration};

/// A press that was meant for something below or before what just appeared does
/// not count.
pub const SETTLE: Duration = Duration::from_millis(400);

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    reach(
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(words(label))
            .cursor_pointer(),
    )
}

/// Choose the colors together because GPUI accepts only one hover style per element.
pub fn colors(button: Stateful<Div>, ui: UiColors, primary: bool) -> Stateful<Div> {
    if primary {
        button
            .bg(rgb(ui.accent))
            .text_color(rgb(ui.on_accent))
            .hover(|s| s.bg(rgb(ui.accent_hover)))
    } else {
        button.bg(rgb(ui.control)).hover(|s| s.bg(rgb(ui.hover)))
    }
}

/// The line at the edge and the one inside it. Two tones stay visible on every
/// button, whatever its color.
type Ring = [Rgba; 2];

thread_local! {
    /// The colors of the ring while a window draws controls that the keyboard
    /// reaches, see `tabs::bars`. Nothing is a stop at any other time.
    static REACH: Cell<Option<Ring>> = const { Cell::new(None) };
}

/// Let the keyboard reach a control of a bar. [`button`] already does.
pub fn reach(control: Stateful<Div>) -> Stateful<Div> {
    let Some(color) = REACH.get() else {
        return control;
    };
    control
        .tab_index(0)
        .focus(|s| ring_of(s, color))
        // GPUI has the key by now. A list around the button must not get it too.
        .on_key_down(|e, _, cx| {
            if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
            }
        })
}

pub fn set_reach(color: Option<Ring>) {
    REACH.set(color);
}

pub fn reaching() -> bool {
    REACH.get().is_some()
}

/// Draw buttons that are always stops, such as those in a form.
pub fn in_reach<T>(cx: &App, draw: impl FnOnce() -> T) -> T {
    let before = REACH.replace(Some(ring_color(cx)));
    let drawn = draw();
    REACH.set(before);
    drawn
}

/// Draw buttons that are no stops, such as those in the rows of a list.
pub fn out_of_reach<T>(draw: impl FnOnce() -> T) -> T {
    let color = REACH.take();
    let drawn = draw();
    REACH.set(color);
    drawn
}

/// Let a button that opens its menu on the press of the mouse also answer Enter
/// and Space. The menu starts below it.
pub fn on_key_press(
    button: Stateful<Div>,
    press: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    if !reaching() {
        return button;
    }
    button.on_click(move |e, w, cx| {
        if matches!(e, ClickEvent::Keyboard(_)) {
            press(e.position(), w, cx);
        }
    })
}

thread_local! {
    /// Whether the last press of the mouse was on the button of an open menu.
    static ON_OPEN: Cell<bool> = const { Cell::new(false) };
}

/// The button of a menu that closes at any press outside it. Such a press on
/// the button itself closes the menu too, and must not open it again when it
/// ends. Enter still reaches `press`.
pub fn opener(
    button: Stateful<Div>,
    open: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    button
        .on_mouse_down(MouseButton::Left, move |_, _, _| ON_OPEN.set(open))
        .on_click(move |e, w, cx| {
            if matches!(e, ClickEvent::Keyboard(_)) || !ON_OPEN.take() {
                press(e, w, cx);
            }
        })
}

/// What had the keyboard in a window before it went to the bars.
#[derive(Default)]
struct Origins(HashMap<WindowId, FocusHandle>);
impl Global for Origins {}

pub fn set_origin(window: WindowId, origin: Option<FocusHandle>, cx: &mut App) {
    let origins = &mut cx.default_global::<Origins>().0;
    match origin {
        Some(origin) => origins.insert(window, origin),
        None => origins.remove(&window),
    };
}

/// Whether the keyboard is on the bars of this window.
pub fn walking(w: &Window, cx: &App) -> bool {
    let origins = cx.try_global::<Origins>();
    origins.is_some_and(|origins| origins.0.contains_key(&w.window_handle().window_id()))
}

/// The view that gets the keyboard back when a menu or dialog closes. A button
/// of a bar is no such place, because it is a stop only for a while.
pub fn keyboard(w: &Window, cx: &App) -> Option<FocusHandle> {
    let origins = cx.try_global::<Origins>();
    origins
        .and_then(|origins| origins.0.get(&w.window_handle().window_id()).cloned())
        .or_else(|| w.focused(cx))
}

/// The click of a button that goes away with it, such as one in a row. What
/// comes under the pointer next must not get the second half of a double click.
pub fn once(
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |e, w, cx| {
        if e.click_count() < 2 {
            press(e, w, cx);
        } else {
            cx.stop_propagation();
        }
    }
}

/// GPUI turns the click of a screen reader into one with the mouse on the
/// center. A place or a list can cut that off, and then something else is there.
pub fn pressable(
    element: Stateful<Div>,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let act = Rc::new(act);
    let read = act.clone();
    element
        .on_click(move |_, w, cx| act(w, cx))
        .on_a11y_action(AccessibleAction::Click, move |_, w, cx| read(w, cx))
}

/// A button that stays in its place while it has nothing to do. Readers say so.
/// Callers dim it and leave out the click.
pub fn disabled(button: Stateful<Div>) -> Stateful<Div> {
    button
        .cursor_default()
        .a11y_synthetic_children(|node| node.parent_node().set_disabled())
}

/// Mark the control that Enter presses. The ring takes no room.
pub fn ring<S: Styled>(style: S, cx: &App) -> S {
    ring_of(style, ring_color(cx))
}

pub fn ring_color(cx: &App) -> Ring {
    let ui = Theme::get(cx).ui();
    [rgb(ui.text), rgb(ui.panel)]
}

fn ring_of<S: Styled>(style: S, [edge, inner]: Ring) -> S {
    let line = |color: Rgba, width| {
        BoxShadow::new(px(0.), px(0.), color.into())
            .spread_radius(px(width))
            .inset()
    };
    // The second one covers the first one up to its own width.
    style.shadow(vec![line(inner, 3.), line(edge, 2.)])
}

/// A button of an overlay that Tab reaches. Enter and Space press it. Views
/// without an overlay have stops only while the keyboard is on their bars,
/// because Tab belongs to the program.
pub fn stop(button: Stateful<Div>, cx: &App) -> Stateful<Div> {
    button.tab_index(0).focus(|s| ring(s, cx))
}

/// The stop that has the keyboard when the overlay opens.
pub fn first_stop(button: Stateful<Div>, focus: &FocusHandle, cx: &App) -> Stateful<Div> {
    button.track_focus(focus).focus(|s| ring(s, cx))
}

pub fn step(back: bool, w: &mut Window, cx: &mut App) {
    if back {
        w.focus_prev(cx);
    } else {
        w.focus_next(cx);
    }
}

/// The rounded container around the touching buttons of a mode switch.
pub fn switch(padding: f32, cx: &App) -> Div {
    div()
        .flex_none()
        .flex()
        .p(px(padding))
        .rounded_lg()
        .bg(rgb(Theme::get(cx).background.0))
}

/// One mode in a [`switch`]. The accent fills the current one.
pub fn mode(label: &'static str, icon: Div, size: f32, selected: bool, cx: &App) -> Stateful<Div> {
    let theme = Theme::get(cx);
    let text = crate::i18n::tr(label);
    button(label, text)
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .tooltip(crate::tabs::tip(text))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .map(|s| {
            if selected {
                s.bg(rgb(theme.accent.0))
                    .text_color(rgb(theme.accent.ink(0xffffff)))
            } else {
                s.text_color(rgb(theme.foreground.0))
                    .hover(|s| s.bg(rgb(theme.background.mix(theme.accent, 20).0)))
            }
        })
        .child(icon)
}
