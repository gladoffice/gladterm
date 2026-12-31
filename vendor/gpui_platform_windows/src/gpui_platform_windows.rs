// Modified by GladTerm. See NOTICE.md.
#![cfg(target_os = "windows")]

mod clipboard;
mod destination_list;
mod dialog;
mod direct_manipulation;
mod direct_write;
mod dispatcher;
mod display;
mod drag_source;
mod events;
mod graphics;
mod keyboard;
mod platform;
mod session_end;
mod system_notifications;
mod system_settings;
mod util;
mod vsync;
mod window;
mod wrapper;

pub(crate) use clipboard::*;
pub(crate) use destination_list::*;
pub(crate) use direct_write::*;
pub(crate) use dispatcher::*;
pub(crate) use display::*;
pub(crate) use events::*;
pub(crate) use keyboard::*;
pub(crate) use platform::*;
pub(crate) use system_notifications::*;
pub(crate) use system_settings::*;
pub(crate) use util::*;
pub(crate) use vsync::*;
pub(crate) use window::*;
pub(crate) use wrapper::*;

/// Used by GladTerm to cut text only after the clipboard has it.
pub use clipboard::clipboard_written;
pub use direct_write::DirectWriteTextSystem;
/// Added by GladTerm for a test of the desktop, since nothing runs the tests of this crate.
pub use drag_source::file_list;
pub use platform::WindowsPlatform;
/// Added by GladTerm to ask about unsaved work before the user signs out.
pub use session_end::{SessionAnswer, SessionEvent, on_session_end};

pub(crate) use windows::Win32::Foundation::HWND;
