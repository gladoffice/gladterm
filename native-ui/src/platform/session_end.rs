//! Windows asks before the user signs out, restarts or shuts down.
use gpui::{App, AppContext};
use gpui_platform_windows::{
    SessionAnswer::{Agree, Refuse},
    SessionEvent, on_session_end,
};
use windows::Win32::System::Threading::SetProcessShutdownParameters;

/// `stops` tells why the session cannot end now. `save` runs right before it ends.
pub fn install(cx: &App, stops: fn(&mut App) -> Option<&'static str>, save: fn(&mut App)) {
    // Programs with a higher level end first. All others start at 0x280, also the
    // service and the shells, which could end before the user goes back.
    // SAFETY: the call only changes a number of this process.
    if let Err(error) = unsafe { SetProcessShutdownParameters(0x300, 0) } {
        eprintln!("Terminals can end before unsaved work stops a sign-out. {error}");
    }
    let cx = cx.to_async();
    on_session_end(move |window, event| {
        // The message can arrive while a view waits for the system. Another
        // update would panic then, and nobody knows whether work is unsaved.
        if cx.clone().update_window(window, |_, _, _| ()).is_err() {
            return Refuse(None);
        }
        cx.update(|cx| match event {
            SessionEvent::Asks => match stops(cx) {
                Some(reason) => Refuse(Some(reason.to_owned())),
                None => Agree,
            },
            SessionEvent::Ends => {
                save(cx);
                Agree
            }
        })
    });
}
