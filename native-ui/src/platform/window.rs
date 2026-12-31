use gpui::{
    App, Bounds, DispatchPhase, DisplayId, IntoElement, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, Pixels, PlatformDisplay, PlatformInput, Point, Size, Styled, TitlebarOptions,
    Window, WindowBounds, WindowDecorations, WindowOptions,
};

/// macOS draws its own window buttons on the left of our title bar, and its
/// own border with the resize edges.
pub const NATIVE_BUTTONS: bool = cfg!(target_os = "macos");
/// We draw the buttons of Windows, but the system shows its layouts at the one
/// that maximizes. Its frame has the shadow and the edges to resize.
const SYSTEM_FRAME: bool = cfg!(windows);
/// GPUI adds that frame around the given bounds, half of its height above them.
/// Our title bar covers the top, so the window ends up this much higher.
const FRAME_ABOVE: Pixels = gpui::px(if SYSTEM_FRAME { 4. } else { 0. });
/// The width that they need.
pub const NATIVE_BUTTONS_WIDTH: Pixels = gpui::px(80.);

/// Let the application draw the title bar.
pub fn with_own_title_bar(options: WindowOptions) -> WindowOptions {
    if !NATIVE_BUTTONS && !SYSTEM_FRAME {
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
        app_owns_titlebar_drag: NATIVE_BUTTONS,
        ..options
    }
}

/// GPUI keeps the last position when the pointer leaves the window, and paints
/// what was there as hovered. Move it out, unless a drag goes on outside.
pub fn hover_end() -> impl IntoElement {
    let paint = |_, (), w: &mut Window, _: &mut App| {
        w.on_mouse_event(|e: &MouseExitEvent, phase, w, cx| {
            // After a key, nothing looks hovered until the pointer moves again.
            if phase != DispatchPhase::Bubble
                || e.pressed_button.is_some()
                || cx.has_active_drag()
                || w.last_input_was_keyboard()
            {
                return;
            }
            let modifiers = e.modifiers;
            w.defer(cx, move |w, cx| {
                let outside = MouseMoveEvent {
                    position: gpui::point(gpui::px(-1.), gpui::px(-1.)),
                    pressed_button: None,
                    modifiers,
                };
                w.dispatch_event(PlatformInput::MouseMove(outside), cx);
            });
        });
    };
    gpui::canvas(|_, _, _| (), paint).absolute()
}

/// Show the window in front of other programs and give it the keyboard. On
/// Wayland this needs the token that the desktop environment gave with a click.
pub fn raise(token: Option<String>, w: &Window, cx: &gpui::App) {
    #[cfg(target_os = "linux")]
    gpui_platform_linux::with_activation_token(token, || w.activate_window());
    #[cfg(not(target_os = "linux"))]
    drop(token);
    // A window comes to the front only within its application.
    if cfg!(target_os = "macos") {
        cx.activate(true);
    }
    #[cfg(not(target_os = "linux"))]
    w.activate_window();
}

/// Maximize the window or restore it.
pub fn zoom(w: &Window) {
    #[cfg(windows)]
    if w.is_maximized() {
        return windows::restore(w);
    }
    w.zoom_window();
}

/// Let the system show its layouts while the pointer is over this button.
pub fn layout_button<E: gpui::InteractiveElement>(button: E) -> E {
    if SYSTEM_FRAME {
        button.window_control_area(gpui::WindowControlArea::Max)
    } else {
        button
    }
}

#[cfg(windows)]
pub mod windows {
    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        Graphics::Gdi::*,
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        UI::{Input::KeyboardAndMouse::ReleaseCapture, WindowsAndMessaging::*},
    };

    /// A program with windows has no other place for an error at its start.
    pub fn report(result: anyhow::Result<()>) -> anyhow::Result<()> {
        if let Err(error) = &result {
            let text = windows::core::HSTRING::from(format!("{error:#}"));
            // SAFETY: both texts live until the user closes the message.
            unsafe {
                MessageBoxW(
                    None,
                    &text,
                    windows::core::w!("GladTerm"),
                    MB_OK | MB_ICONERROR,
                )
            };
        }
        result
    }

    fn handle(w: &Window) -> Option<HWND> {
        match HasWindowHandle::window_handle(w).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
            _ => None,
        }
    }

    /// Start the move that the system runs itself, with its snapping. Post the
    /// message, because the move has its own loop and GPUI still handles the
    /// button here.
    pub(super) fn drag(w: &Window) {
        let Some(window) = handle(w) else { return };
        // SAFETY: the calls only take the handle of a live window.
        unsafe {
            let _ = ReleaseCapture();
            let caption = WPARAM((SC_MOVE | HTCAPTION) as usize);
            let _ = PostMessageW(Some(window), WM_SYSCOMMAND, caption, LPARAM(0));
        }
    }

    pub(super) fn restore(w: &Window) {
        if let Some(window) = handle(w) {
            // SAFETY: the call only takes the handle of a live window.
            let _ = unsafe { ShowWindowAsync(window, SW_RESTORE) };
        }
    }

    /// The number of the window for `picture`.
    pub fn number(w: &Window) -> Option<isize> {
        handle(w).map(|window| window.0 as isize)
    }

    /// The contents of the window as RGB, also below other windows. The window
    /// draws itself meanwhile, so call this from another thread.
    pub fn picture(number: isize) -> Option<image::RgbImage> {
        const PW_CLIENTONLY: u32 = 1;
        const PW_RENDERFULLCONTENT: u32 = 2;
        let window = HWND(number as *mut _);
        // SAFETY: every object is released below and the bits are read into a
        // buffer of the size that the header describes.
        unsafe {
            let mut area = RECT::default();
            GetClientRect(window, &mut area).ok()?;
            let (width, height) = (area.right, area.bottom);
            if width <= 0 || height <= 0 || IsIconic(window).as_bool() {
                return None;
            }
            let screen = GetDC(Some(window));
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let before = SelectObject(memory, bitmap.into());
            let flags = PRINT_WINDOW_FLAGS(PW_CLIENTONLY | PW_RENDERFULLCONTENT);
            let drawn = PrintWindow(window, memory, flags).as_bool();
            SelectObject(memory, before);
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    // The first row is the top one.
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; width as usize * height as usize * 4];
            let rows = GetDIBits(
                memory,
                bitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(Some(window), screen);
            if !drawn || rows != height {
                return None;
            }
            let rgb = pixels
                .as_chunks()
                .0
                .iter()
                .flat_map(|[blue, green, red, _]| [*red, *green, *blue])
                .collect();
            image::RgbImage::from_raw(width as u32, height as u32, rgb)
        }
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
            zoom(w);
        } else if SYSTEM_FRAME {
            #[cfg(windows)]
            windows::drag(w);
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
            zoom(w);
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

/// The desktop on Linux chooses the screen. X11 would take the number of a
/// screen for something else.
const CHOOSES_SCREEN: bool = cfg!(any(target_os = "macos", windows));

/// The screen of this window, for another one that opens beside it. Without
/// it GPUI takes the primary screen.
pub fn screen(w: &Window, cx: &App) -> Option<DisplayId> {
    let display = w.display(cx).filter(|_| CHOOSES_SCREEN)?;
    Some(display.id())
}

/// What the system calls a screen, also after a restart. JSON has no larger numbers.
type ScreenName = (u64, u64);

fn name(display: &dyn PlatformDisplay) -> Option<ScreenName> {
    display.uuid().ok().map(|uuid| uuid.as_u64_pair())
}

/// The screen of a saved window. Bounds alone cannot tell, because macOS counts
/// from the corner of each screen and scaled screens overlap on Windows.
fn chosen(
    saved: Option<ScreenName>,
    center: Point<Pixels>,
    screens: &[(Option<ScreenName>, Bounds<Pixels>)],
) -> Option<usize> {
    let named = saved.and_then(|saved| screens.iter().position(|s| s.0 == Some(saved)));
    named.or_else(|| screens.iter().position(|s| s.1.contains(&center)))
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Placement {
    bounds: Bounds<Pixels>,
    maximized: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    screen: Option<ScreenName>,
}

pub fn minimum_size() -> Size<Pixels> {
    gpui::size(gpui::px(540.), gpui::px(360.))
}

/// The bounds that keep a window with its frame inside this part of the screen.
pub fn room(area: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        gpui::point(area.left(), area.top() + FRAME_ABOVE),
        area.size,
    )
}

/// A position on a screen as GPUI places windows there. Windows counts from the
/// corner of the work area, also when the taskbar is at the top or on the left.
pub fn placed(origin: Point<Pixels>, display: &dyn PlatformDisplay) -> Point<Pixels> {
    if SYSTEM_FRAME {
        origin - (display.visible_bounds().origin - display.bounds().origin)
    } else {
        origin
    }
}

/// The part of a screen without the taskbar, as GPUI places windows in it.
fn work_area(display: &dyn PlatformDisplay) -> Bounds<Pixels> {
    let visible = display.visible_bounds();
    Bounds::new(placed(visible.origin, display), visible.size)
}

/// Bounds for a window without a saved place.
pub fn first_bounds(size: Size<Pixels>, cx: &App) -> Bounds<Pixels> {
    match cx.primary_display() {
        Some(display) if SYSTEM_FRAME => inside(size, work_area(display.as_ref())),
        _ => Bounds::centered(None, size, cx),
    }
}

/// The middle of the screen, with some space around a window that fills it.
fn inside(size: Size<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let room = room(area);
    let most = room.size.map(|length| length - gpui::px(16.));
    Bounds::centered_at(room.center(), size.min(&most))
}

/// Move a saved window into this part of the screen. One that fits stays the
/// same, so repeated launches change nothing.
fn fit(mut bounds: Bounds<Pixels>, area: Bounds<Pixels>, relocate: bool) -> Bounds<Pixels> {
    let room = room(area);
    let min = minimum_size();
    bounds.size.width = bounds.size.width.max(min.width).min(room.size.width);
    bounds.size.height = bounds.size.height.max(min.height).min(room.size.height);
    if relocate {
        return Bounds::centered_at(room.center(), bounds.size);
    }
    bounds.origin.x = bounds
        .left()
        .max(room.left())
        .min(room.right() - bounds.size.width);
    bounds.origin.y = bounds
        .top()
        .max(room.top())
        .min(room.bottom() - bounds.size.height);
    bounds
}

impl Placement {
    /// A saved layout can come from a file that anybody can edit.
    pub fn plausible(&self) -> bool {
        let Bounds { origin, size } = self.bounds;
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
            screen: (w.display(cx).filter(|_| CHOOSES_SCREEN)).and_then(|d| name(d.as_ref())),
        }
    }

    /// The bounds and the screen they belong to.
    pub fn restore(self, cx: &App) -> (WindowBounds, Option<DisplayId>) {
        let mut bounds = self.bounds;
        let displays = cx.displays();
        let screens: Vec<_> = (displays.iter())
            .map(|d| (self.screen.and_then(|_| name(d.as_ref())), d.bounds()))
            .collect();
        let display = chosen(self.screen, bounds.center(), &screens).map(|i| displays[i].clone());
        let screen = display.as_ref().filter(|_| CHOOSES_SCREEN).map(|d| d.id());
        let relocate = display.is_none();
        // Wayland supplies no global window origin. Clamping to the monitor
        // at (0, 0) could shrink a window last used on a larger second screen.
        if cx.compositor_name() != "Wayland"
            && let Some(display) = display.or_else(|| cx.primary_display())
        {
            bounds = fit(bounds, work_area(display.as_ref()), relocate);
        }
        let bounds = if self.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        };
        (bounds, screen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    /// Work areas with a taskbar: 1366x768, and 1920x1080 at 125% and 100%.
    const AREAS: [(f32, f32); 3] = [(1366., 720.), (1536., 816.), (1920., 1032.)];

    fn area((width, height): (f32, f32)) -> Bounds<Pixels> {
        // The taskbar can also be at the top or on the left.
        Bounds::new(point(px(20.), px(48.)), size(px(width), px(height)))
    }

    /// What people see of a window with these bounds.
    fn seen(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        Bounds::new(bounds.origin - point(px(0.), FRAME_ABOVE), bounds.size)
    }

    fn contains(area: Bounds<Pixels>, other: Bounds<Pixels>) -> bool {
        area.left() <= other.left()
            && area.top() <= other.top()
            && area.right() >= other.right()
            && area.bottom() >= other.bottom()
    }

    #[test]
    fn a_saved_window_returns_to_its_screen_while_that_exists() {
        let screen = |x: f32| Bounds::new(point(px(x), px(0.)), size(px(1920.), px(1080.)));
        let center = point(px(2000.), px(500.));
        let (left, right) = (Some((1, 1)), Some((2, 2)));
        // Windows: side by side. The name wins over the place.
        let screens = [(left, screen(0.)), (right, screen(1920.))];
        assert_eq!(chosen(right, center, &screens), Some(1));
        assert_eq!(chosen(left, center, &screens), Some(0));
        // A layout of an older version, or a screen that is gone.
        assert_eq!(chosen(None, center, &screens), Some(1));
        assert_eq!(chosen(Some((3, 3)), center, &screens), Some(1));
        assert_eq!(chosen(right, center, &screens[..1]), None);
        // macOS: every screen starts at zero.
        let screens = [(left, screen(0.)), (right, screen(0.))];
        assert_eq!(chosen(right, point(px(9.), px(9.)), &screens), Some(1));
    }

    #[test]
    fn a_saved_window_of_an_older_version_has_no_screen() {
        let bounds = Bounds::new(point(px(1.), px(2.)), size(px(700.), px(500.)));
        let mut placement = Placement {
            bounds,
            maximized: false,
            screen: None,
        };
        let old = serde_json::to_string(&placement).unwrap();
        assert!(!old.contains("screen"));
        assert_eq!(
            serde_json::from_str::<Placement>(&old).unwrap().screen,
            None
        );
        placement.screen = Some((u64::MAX, 7));
        let new = serde_json::to_string(&placement).unwrap();
        let read: Placement = serde_json::from_str(&new).unwrap();
        assert_eq!(read.screen, placement.screen);
    }

    #[test]
    fn the_first_window_keeps_its_edges_on_the_screen() {
        for area in AREAS.map(area) {
            let window = seen(inside(crate::grid::initial_size(), area));
            assert!(contains(area, window), "{area:?} {window:?}");
            assert!(window.top() >= area.top() + px(8.));
        }
    }

    #[test]
    fn a_saved_window_moves_into_the_screen_once_and_never_shrinks() {
        for area in AREAS.map(area) {
            let full = room(area);
            let small = Bounds::new(
                full.origin + point(px(9.), px(7.)),
                size(px(700.), px(500.)),
            );
            for valid in [full, small] {
                assert_eq!(fit(valid, area, false), valid);
            }
            let wrong = [
                area,
                Bounds::new(
                    area.origin - point(px(90.), px(90.)),
                    area.size.map(|length| length * 2.),
                ),
                Bounds::new(point(area.right(), area.bottom()), minimum_size()),
            ];
            for bounds in wrong {
                for relocate in [false, true] {
                    let fitted = fit(bounds, area, relocate);
                    assert!(contains(area, seen(fitted)), "{area:?} {fitted:?}");
                    assert_eq!(fit(fitted, area, false), fitted);
                }
            }
        }
    }
}
