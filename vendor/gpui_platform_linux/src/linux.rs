#[cfg(any(feature = "wayland", feature = "x11"))]
mod a11y;
mod dispatcher;
mod display_connection;
mod headless;
mod keyboard;
mod platform;
#[cfg(any(feature = "wayland", feature = "x11"))]
mod power;
mod system_notifications;
#[cfg(any(feature = "wayland", feature = "x11"))]
mod text_system;
#[cfg(feature = "wayland")]
mod wayland;
#[cfg(feature = "x11")]
mod x11;

#[cfg(any(feature = "wayland", feature = "x11"))]
mod xdg_desktop_portal;

pub use dispatcher::*;
pub(crate) use display_connection::{Backend, DisplayConnection, select_backend};
pub(crate) use headless::*;
pub(crate) use keyboard::*;
pub(crate) use platform::*;
#[cfg(any(feature = "wayland", feature = "x11"))]
pub(crate) use text_system::*;
#[cfg(feature = "wayland")]
pub(crate) use wayland::*;
#[cfg(feature = "x11")]
pub(crate) use x11::*;

use std::rc::Rc;

use gpui::WindowingModes;

// Modified by GladTerm. FileDrop events alone leave GPUI in keyboard mode,
// which suppresses hover and drop handlers until the next real pointer move.
#[cfg(any(feature = "wayland", feature = "x11"))]
fn workspace_pointer(position: gpui::Point<gpui::Pixels>) -> gpui::PlatformInput {
    gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
        position,
        pressed_button: Some(gpui::MouseButton::Left),
        modifiers: gpui::Modifiers::default(),
    })
}

/// Added by GladTerm. The `text/uri-list` that other programs get in a file drag.
#[cfg(any(feature = "wayland", feature = "x11"))]
pub fn file_uri_list(paths: &gpui::FileDragPaths) -> String {
    paths
        .entries()
        .iter()
        .filter_map(|(path, _)| http_client::Url::from_file_path(path).ok())
        .map(|url| format!("{url}\r\n"))
        .collect()
}

thread_local! {
    static ACTIVATION_TOKEN: std::cell::Cell<Option<String>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    static CLIPBOARD_WRITTEN: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Added by GladTerm. Whether the last copy worked, so that Cut can keep the text.
pub fn clipboard_written() -> bool {
    CLIPBOARD_WRITTEN.get()
}

/// Added by GladTerm. The first window that activates itself during `run` uses this
/// token of another program, which had the click of the user. X11 needs none. A
/// later activation never gets it.
pub fn with_activation_token<R>(token: Option<String>, run: impl FnOnce() -> R) -> R {
    ACTIVATION_TOKEN.set(token);
    let result = run();
    ACTIVATION_TOKEN.set(None);
    result
}

/// Returns the default platform implementation for the current OS.
///
/// A windowed platform connects to the display server the process environment names, or starts
/// headless when it names none, and can switch between those modes later. A headless platform
/// stays headless.
pub fn current_platform(headless: bool) -> Rc<dyn gpui::Platform> {
    if headless || std::env::var_os("GPUI_HEADLESS").is_some() {
        linux_platform(WindowingModes::HEADLESS)
    } else {
        linux_platform(WindowingModes::all())
    }
}

/// Returns a platform that may switch among `allowed_modes`.
///
/// It starts windowed in the process's own environment, or headless if that names no allowed
/// display server. Set another initial mode with [`gpui::Application::with_windowing`].
pub fn linux_platform(allowed_modes: WindowingModes) -> Rc<dyn gpui::Platform> {
    Rc::new(LinuxPlatform::new(allowed_modes))
}
