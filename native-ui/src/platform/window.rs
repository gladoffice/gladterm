use gpui::{
    App, MouseDownEvent, MouseMoveEvent, Pixels, Point, Size, TitlebarOptions, Window,
    WindowBounds, WindowDecorations, WindowOptions,
};

/// macOS draws its own window buttons on the left of our title bar, and its
/// own border with the resize edges.
pub const NATIVE_BUTTONS: bool = cfg!(target_os = "macos");
/// The width that they need.
pub const NATIVE_BUTTONS_WIDTH: Pixels = gpui::px(80.);

/// Let the application draw the title bar.
pub fn with_own_title_bar(options: WindowOptions) -> WindowOptions {
    if !NATIVE_BUTTONS {
        return WindowOptions {
            window_decorations: Some(WindowDecorations::Client),
            ..options
        };
    }
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            traffic_light_position: Some(gpui::point(
                gpui::px(14.),
                gpui::px((crate::BAR - 14.) / 2.),
            )),
            ..Default::default()
        }),
        app_owns_titlebar_drag: true,
        ..options
    }
}

#[derive(Default)]
pub enum TitleDrag {
    #[default]
    Idle,
    Pressed(Point<Pixels>),
    Restoring,
}

impl TitleDrag {
    pub fn press(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &App) {
        if w.default_prevented() || w.is_fullscreen() {
            return;
        }
        w.prevent_default();
        if NATIVE_BUTTONS && event.click_count == 2 {
            // The user can choose what this does in the system settings.
            w.titlebar_double_click();
        } else if NATIVE_BUTTONS {
            w.start_window_move();
        } else if event.click_count == 2 {
            w.zoom_window();
        } else if w.is_maximized() {
            *self = Self::Pressed(event.position);
            // Let Wayland keep the native pointer anchor when supported. Weston
            // ignores this request while maximized and keeps sending motion.
            // GPUI's X11 move ungrabs the pointer, so wait for an actual drag.
            if cx.compositor_name() == "Wayland" {
                w.start_window_move();
            }
        } else {
            w.start_window_move();
        }
    }

    // The compositor must see the restored surface commit before the move.
    pub fn resume<T: 'static>(
        &self,
        w: &mut Window,
        cx: &mut gpui::Context<T>,
        drag: fn(&mut T) -> &mut Self,
    ) {
        if matches!(self, Self::Restoring) && !w.is_maximized() {
            cx.on_next_frame(w, move |root, w, _| {
                let state = drag(root);
                if matches!(state, Self::Restoring) && !w.is_fullscreen() {
                    *state = Self::Idle;
                    w.start_window_move();
                }
            });
        }
    }

    pub fn motion(&mut self, event: &MouseMoveEvent, w: &mut Window) {
        let Self::Pressed(origin) = *self else { return };
        if !event.dragging() || !w.is_maximized() || w.is_fullscreen() {
            *self = Self::Idle;
        } else if (event.position - origin).magnitude() >= 4. {
            *self = Self::Restoring;
            w.zoom_window();
        }
    }
}

/// Wayland may leave the size unspecified when leaving full screen.
/// GPUI 0.3 then keeps the full-screen extent at the old origin.
#[derive(Default)]
pub struct FullscreenRestore(Option<(Size<Pixels>, Size<Pixels>)>);

impl FullscreenRestore {
    /// A scheduled resize produces a new bounds notification for layout.
    pub fn pending(&mut self, w: &mut Window, cx: &App) -> bool {
        if cx.compositor_name() != "Wayland" {
            return false;
        }
        if let WindowBounds::Fullscreen(bounds) = w.window_bounds() {
            self.0 = Some((bounds.size, w.viewport_size()));
        } else if let Some((restore, full)) = self.0.take()
            && !w.is_maximized()
            && w.viewport_size() == full
            && restore != full
        {
            w.on_next_frame(move |w, _| w.resize(restore));
            return true;
        }
        false
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Placement {
    bounds: gpui::Bounds<Pixels>,
    maximized: bool,
}

pub fn minimum_size() -> Size<Pixels> {
    gpui::size(gpui::px(540.), gpui::px(360.))
}

impl Placement {
    /// A saved layout can come from a file that anybody can edit.
    pub fn plausible(&self) -> bool {
        let gpui::Bounds { origin, size } = self.bounds;
        [origin.x, origin.y, size.width, size.height]
            .into_iter()
            .all(|n| f32::from(n).abs() < 100_000.)
            && size.width >= minimum_size().width
            && size.height >= minimum_size().height
    }

    pub fn capture(w: &Window, cx: &App) -> Self {
        let state = w.window_bounds();
        let mut bounds = state.get_bounds();
        // GPUI 0.3 adds two device pixels to CreateWindow's x coordinate.
        // Undo that offset so repeated launches don't drift across the desktop.
        if cx.compositor_name() == "X11" {
            bounds.origin.x -= gpui::px(2. / w.scale_factor());
        }
        Self {
            bounds,
            maximized: matches!(state, WindowBounds::Maximized(_)),
        }
    }

    pub fn restore(self, cx: &App) -> WindowBounds {
        let mut bounds = self.bounds;
        let display = cx
            .displays()
            .into_iter()
            .find(|d| d.bounds().contains(&bounds.center()));
        let relocate = display.is_none();
        // Wayland supplies no global window origin. Clamping to the monitor
        // at (0, 0) could shrink a window last used on a larger second screen.
        if cx.compositor_name() != "Wayland"
            && let Some(display) = display.or_else(|| cx.primary_display())
        {
            let area = display.visible_bounds();
            let min = minimum_size();
            bounds.size.width = bounds.size.width.max(min.width).min(area.size.width);
            bounds.size.height = bounds.size.height.max(min.height).min(area.size.height);
            if relocate {
                bounds = gpui::Bounds::centered_at(area.center(), bounds.size);
            } else {
                bounds.origin.x = bounds
                    .left()
                    .max(area.left())
                    .min(area.right() - bounds.size.width);
                bounds.origin.y = bounds
                    .top()
                    .max(area.top())
                    .min(area.bottom() - bounds.size.height);
            }
        }
        if self.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }
    }
}
