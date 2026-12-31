//! Windows asks before the user signs out, restarts or shuts down.
use gpui::{App, AppContext};
pub use gpui_platform_windows::SessionAnswer;

/// The flag tells that the session ends in any case.
pub fn install(cx: &App, ask: fn(&mut App, bool) -> SessionAnswer) {
    let cx = cx.to_async();
    gpui_platform_windows::before_session_ends(move |window, certain| {
        // The question can arrive while a view waits for the system. Another
        // update would panic then, and nobody knows whether work is unsaved.
        if cx.clone().update_window(window, |_, _, _| ()).is_err() {
            return SessionAnswer::Refuse(None);
        }
        cx.update(|cx| ask(cx, certain))
    });
}
