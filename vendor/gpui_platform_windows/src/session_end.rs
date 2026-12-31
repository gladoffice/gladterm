// Added by GladTerm to ask the application before the user signs out. See NOTICE.md.
//! Windows asks every window before the user signs out, restarts or shuts down.
//! It also asks when an installer wants to close the program. One visible window
//! answers for all, because Windows ignores a refusal of a program without one.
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

pub enum SessionAnswer {
    Agree,
    /// Windows shows the reason, and the user decides.
    Refuse(Option<String>),
}

/// Gets the window that answers, and whether the session ends in any case.
type Ask = Box<dyn Fn(AnyWindowHandle, bool) -> SessionAnswer>;

thread_local! {
    static ASK: OnceCell<Ask> = const { OnceCell::new() };
    /// The window that refused last.
    static REFUSED: Cell<Option<(HWND, AnyWindowHandle)>> = const { Cell::new(None) };
}

/// Call this on the main thread. Windows waits about five seconds for an answer.
pub fn before_session_ends(ask: impl Fn(AnyWindowHandle, bool) -> SessionAnswer + 'static) {
    ASK.with(|hook| _ = hook.set(Box::new(ask)));
}

fn ask(window: AnyWindowHandle, certain: bool) -> SessionAnswer {
    ASK.with(|hook| {
        hook.get()
            .map_or(SessionAnswer::Agree, |ask| ask(window, certain))
    })
}

/// Answer `WM_QUERYENDSESSION`.
pub(crate) fn query(hwnd: HWND, window: AnyWindowHandle, lparam: LPARAM) -> isize {
    withdraw();
    let certain = lparam.0 as u32 & ENDSESSION_CRITICAL != 0;
    match ask(window, certain) {
        SessionAnswer::Refuse(reason) if !certain => {
            REFUSED.set(Some((hwnd, window)));
            if let Some(reason) = reason {
                // SAFETY: the window is alive and belongs to this thread.
                let shown = unsafe { ShutdownBlockReasonCreate(hwnd, &HSTRING::from(reason)) };
                if let Err(error) = shown {
                    log::warn!("Windows does not show why the session cannot end: {error}");
                }
            }
            0
        }
        _ => 1,
    }
}

/// Handle `WM_ENDSESSION`. After a refusal the user has either gone back or
/// ends the session all the same.
pub(crate) fn decided(ends: bool) {
    if let Some(window) = withdraw()
        && ends
    {
        ask(window, true);
    }
}

fn withdraw() -> Option<AnyWindowHandle> {
    let (hwnd, window) = REFUSED.take()?;
    // SAFETY: a window that is gone, or had no reason, is only an error.
    let _ = unsafe { ShutdownBlockReasonDestroy(hwnd) };
    Some(window)
}
