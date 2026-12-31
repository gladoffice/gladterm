//! What Search and Settings share: windows of their own beside a main
//! window, with the same title bar. Drawing one must not read `Tabs` or its panes,
//! because GPUI runs the callbacks of a view in the window that drew it last.
use super::{Tabs, board::withdraw_group, toolbar};
use crate::{
    platform::{
        shortcuts::words,
        window::{TitleDrag, hover_end, with_own_title_bar},
    },
    theme::{Preferences, Theme, ui_text},
};
use gpui::{
    App, Bounds, Context, Div, FocusHandle, MouseButton, Pixels, Size, Stateful, Window,
    WindowBounds, WindowHandle, WindowOptions, div, prelude::*, px, rgb, size,
};
use std::time::Duration;

/// Bounds for another window over the middle of this one, kept on its display.
pub(super) fn centered(desired: Size<Pixels>, w: &Window, cx: &App) -> Bounds<Pixels> {
    let mut bounds = Bounds::centered_at(w.bounds().center(), desired);
    if let Some(display) = w.display(cx) {
        let visible = crate::platform::window::room(display.visible_bounds());
        bounds.size = desired.min(&visible.size);
        let last = gpui::point(
            visible.right() - bounds.size.width,
            visible.bottom() - bounds.size.height,
        );
        let origin = bounds.origin.clamp(&visible.origin, &last);
        bounds.origin = crate::platform::window::placed(origin, display.as_ref());
    }
    bounds
}

/// A window over the middle of this one. `grow` is what each step of a larger
/// interface text adds to its size.
pub(super) fn options(
    [width, height]: [f32; 2],
    grow: [f32; 2],
    [min_width, min_height]: [f32; 2],
    w: &Window,
    cx: &App,
) -> WindowOptions {
    let extra = f32::from(cx.global::<Preferences>().ui_size.saturating_sub(16));
    let desired = size(px(width + grow[0] * extra), px(height + grow[1] * extra));
    with_own_title_bar(WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(centered(desired, w, cx))),
        display_id: crate::platform::window::screen(w, cx),
        app_id: gladterm_control::app_id().ok().map(Into::into),
        window_min_size: Some(size(px(min_width), px(min_height))),
        ..Default::default()
    })
}

/// Close this window and return to the main one.
pub(super) fn close(main: WindowHandle<Tabs>, w: &mut Window, cx: &mut App) {
    let _ = main.update(cx, |tabs, w, _| {
        // Escape can still be held when the keyboard arrives there.
        tabs.swallow_held = true;
        w.activate_window();
    });
    leave(main, w, cx);
}

/// Remove this window after it asked for the main one. On Wayland, GNOME restores
/// a minimized window only while the window that asks still exists. An empty one
/// stays for that moment, so that the view here ends at once everywhere.
pub(super) fn leave(main: WindowHandle<Tabs>, w: &mut Window, cx: &mut App) {
    if cx.compositor_name() != "Wayland" {
        return w.remove_window();
    }
    blank(w, cx);
    w.spawn(cx, async move |cx| {
        // Some desktops refuse to move the keyboard.
        for _ in 0..20 {
            async_io::Timer::after(Duration::from_millis(15)).await;
            if cx.update(|_, cx| main.is_active(cx)).ok().flatten() != Some(false) {
                break;
            }
        }
        let _ = cx.update(|w, _| w.remove_window());
    })
    .detach();
}

/// End the view of a window that has to exist a moment longer. Nothing typed
/// into it from now on can get lost, as it takes no text.
pub(super) fn blank(w: &mut Window, cx: &mut App) {
    w.replace_root(cx, |_, _| Leaving);
}

struct Leaving;

impl Render for Leaving {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(Theme::get(cx).ui().panel))
    }
}

/// A button in the title bar.
pub(super) fn action(
    id: &'static str,
    label: &'static str,
    keys: &'static str,
    cx: &App,
) -> Stateful<Div> {
    let theme = Theme::get(cx);
    let ui = theme.ui_on(theme.toolbar);
    crate::button::button(id, label)
        .aria_keyshortcuts(words(keys))
        .tooltip(toolbar::tip(format!("{label} ({keys})")))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_md()
        .size(px(32.))
        .mr_2()
        .hover(|s| s.bg(rgb(ui.hover)))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
}

pub(super) trait ChildWindow: Sized + 'static {
    fn drag(&mut self) -> &mut TitleDrag;

    /// Take back the number of new notifications once the user is here.
    fn watch_focus(w: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_activation(w, |_, w, cx| {
            if w.is_window_active() {
                withdraw_group(cx);
            }
        })
        .detach();
    }

    fn root(focus: &FocusHandle, cx: &Context<Self>) -> Div {
        let ui = Theme::get(cx).ui();
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .font(crate::fonts::Face::Interface.current(cx))
            .text_size(ui_text(cx))
            .bg(rgb(ui.panel))
            .text_color(rgb(ui.text))
            .track_focus(focus)
    }

    /// Let the title bar go on moving the window outside of its own area.
    fn follow_drag(
        &mut self,
        root: Stateful<Div>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.drag().resume(w, cx, Self::drag);
        root.on_mouse_move(cx.listener(|s, e, w, _| s.drag().motion(e, w)))
            .capture_any_mouse_up(cx.listener(|s, _, _, _| *s.drag() = TitleDrag::Idle))
    }

    fn title_bar(cx: &Context<Self>) -> Div {
        let strip = Theme::get(cx).toolbar;
        div()
            .h(px(crate::BAR))
            .flex_none()
            .flex()
            .items_center()
            .pl_4()
            .bg(rgb(strip.0))
            .text_color(rgb(strip.ink(0xd9e2ef)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e, w, cx| s.drag().press(e, w, cx)),
            )
    }

    /// Comes after the title bar and the content, which it lies above.
    fn edges(root: Stateful<Div>, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        root.children(toolbar::window_edges(w, cx))
            .child(hover_end())
    }
}
