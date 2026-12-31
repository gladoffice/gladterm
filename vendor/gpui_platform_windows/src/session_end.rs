// Added by GladTerm to ask the application before the user signs out. See NOTICE.md.
//! Windows asks every window before the user signs out, restarts or shuts down.
//! It also asks when an installer wants to close the program. One visible window
//! answers for all, because Windows ignores a refusal of a program without one.
//! The answer must be quick, so the application saves only when the end is certain.
use gpui::AnyWindowHandle;
use std::cell::{Cell, OnceCell};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy},
        UI::WindowsAndMessaging::ENDSESSION_CRITICAL,
    },
    core::HSTRING,
};

pub enum SessionEvent {
    /// Whether the session may end.
    Asks,
    /// It ends now, also after a refusal.
    Ends,
}

pub enum SessionAnswer {
    Agree,
    /// Windows shows the reason, and the user decides.
    Refuse(Option<String>),
}

/// Gets the window that answers. Only `Asks` needs the result.
type Handler = Box<dyn Fn(AnyWindowHandle, SessionEvent) -> SessionAnswer>;

thread_local! {
    static HANDLER: OnceCell<Handler> = const { OnceCell::new() };
    /// The window that answered last.
    static ANSWERED: Cell<Option<HWND>> = const { Cell::new(None) };
}

/// Call this once on the main thread.
pub fn on_session_end(handler: impl Fn(AnyWindowHandle, SessionEvent) -> SessionAnswer + 'static) {
    HANDLER.with(|hook| _ = hook.set(Box::new(handler)));
}

fn send(window: AnyWindowHandle, event: SessionEvent) -> SessionAnswer {
    HANDLER.with(|hook| {
        hook.get()
            .map_or(SessionAnswer::Agree, |handler| handler(window, event))
    })
}

/// Answer `WM_QUERYENDSESSION`.
pub(crate) fn query(hwnd: HWND, window: AnyWindowHandle, lparam: LPARAM) -> isize {
    take_answer();
    ANSWERED.set(Some(hwnd));
    // Nobody can refuse this.
    if lparam.0 as u32 & ENDSESSION_CRITICAL != 0 {
        return 1;
    }
    let SessionAnswer::Refuse(reason) = send(window, SessionEvent::Asks) else {
        return 1;
    };
    if let Some(reason) = reason {
        // SAFETY: the window is alive and belongs to this thread.
        let shown = unsafe { ShutdownBlockReasonCreate(hwnd, &HSTRING::from(reason)) };
        if let Err(error) = shown {
            log::warn!("Windows does not show why the session cannot end: {error}");
        }
    }
    0
}

/// Handle `WM_ENDSESSION`. Every window gets it, and the first one is enough.
/// After a refusal the user has either gone back or ends the session all the same.
/// The window that answered can be gone by now, so the caller names an open one.
pub(crate) fn decided(ends: bool, window: Option<AnyWindowHandle>) {
    if take_answer()
        && ends
        && let Some(window) = window
    {
        send(window, SessionEvent::Ends);
    }
}

/// Forget the last answer and withdraw its reason.
fn take_answer() -> bool {
    let Some(hwnd) = ANSWERED.take() else {
        return false;
    };
    // SAFETY: a window that is gone, or had no reason, is only an error.
    let _ = unsafe { ShutdownBlockReasonDestroy(hwnd) };
    true
}
