use gpui::{App, Pixels, Size, Window, WindowBounds};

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
