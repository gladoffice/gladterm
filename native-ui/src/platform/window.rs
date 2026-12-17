use gpui::{App, MouseDownEvent, MouseMoveEvent, Pixels, Point, Size, Window, WindowBounds};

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
        if event.click_count == 2 {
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
